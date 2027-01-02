//! SQLite history store: battery samples and memory clean events.
//! Data is kept in `%LOCALAPPDATA%\Deryxen\battery.db`.

use crate::battery::{BatterySample, BatterySource, PowerSource};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct CleanEventRow {
    pub id: i64,
    pub timestamp: i64,
    pub freed_bytes: u64,
    pub before_available_bytes: u64,
    pub after_available_bytes: u64,
    pub duration_ms: u64,
    pub trigger: String,
    pub areas: String,
    pub ok: bool,
    pub failed_areas: u32,
    pub skipped_areas: u32,
}

fn map_clean_event_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<CleanEventRow> {
    Ok(CleanEventRow {
        id: r.get(0)?,
        timestamp: r.get(1)?,
        freed_bytes: r.get::<_, i64>(2)?.max(0) as u64,
        before_available_bytes: r.get::<_, i64>(3)?.max(0) as u64,
        after_available_bytes: r.get::<_, i64>(4)?.max(0) as u64,
        duration_ms: r.get::<_, i64>(5)?.max(0) as u64,
        trigger: r.get(6)?,
        areas: r.get(7)?,
        ok: r.get::<_, i64>(8)? != 0,
        failed_areas: r.get::<_, i64>(9)?.max(0) as u32,
        skipped_areas: r.get::<_, i64>(10)?.max(0) as u32,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppUsageRow {
    pub day: String,
    pub app_key: String,
    pub app_name: String,
    pub app_path: Option<String>,
    pub duration_ms: i64,
}

pub struct HistoryStore {
    conn: Connection,
}

impl HistoryStore {
    /// Open or create the database file.
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// In-memory store for tests.
    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> rusqlite::Result<Self> {
        conn.busy_timeout(Duration::from_millis(1500))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS battery_samples (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 ts INTEGER NOT NULL,
                 percent INTEGER,
                 power_source TEXT NOT NULL,
                 charging INTEGER NOT NULL,
                 discharging INTEGER NOT NULL,
                 remaining_mwh INTEGER,
                 full_capacity_mwh INTEGER,
                 rate_mw INTEGER,
                 voltage_mv INTEGER,
                 source TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_battery_samples_ts ON battery_samples(ts);
             CREATE TABLE IF NOT EXISTS clean_events (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 ts INTEGER NOT NULL,
                 freed_bytes INTEGER NOT NULL,
                 before_available_bytes INTEGER NOT NULL,
                 after_available_bytes INTEGER NOT NULL,
                 duration_ms INTEGER NOT NULL,
                 trigger_kind TEXT NOT NULL,
                 areas TEXT NOT NULL,
                 ok INTEGER NOT NULL,
                 failed_areas INTEGER NOT NULL DEFAULT 0,
                 skipped_areas INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS idx_clean_events_ts ON clean_events(ts);
             CREATE TABLE IF NOT EXISTS app_usage (
                 day TEXT NOT NULL,
                 app_key TEXT NOT NULL,
                 app_name TEXT NOT NULL,
                 app_path TEXT,
                 duration_ms INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (day, app_key)
             );
             CREATE INDEX IF NOT EXISTS idx_app_usage_day ON app_usage(day);",
        )?;
        // Older databases were created before failure/skip counts were stored.
        // SQLite has no ADD COLUMN IF NOT EXISTS, so ignore duplicate errors.
        let _ = conn.execute(
            "ALTER TABLE clean_events ADD COLUMN failed_areas INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE clean_events ADD COLUMN skipped_areas INTEGER NOT NULL DEFAULT 0",
            [],
        );
        // Databases made before voltage was recorded keep NULL for old rows.
        let _ = conn.execute(
            "ALTER TABLE battery_samples ADD COLUMN voltage_mv INTEGER",
            [],
        );
        Ok(Self { conn })
    }

    /// Insert one battery sample. Returns the new row id.
    pub fn insert_battery_sample(&self, sample: &BatterySample) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO battery_samples
             (ts, percent, power_source, charging, discharging, remaining_mwh, full_capacity_mwh, rate_mw, voltage_mv, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                sample.timestamp,
                sample.percent.map(|p| p as i64),
                sample.power_source.as_str(),
                sample.charging as i64,
                sample.discharging as i64,
                sample.remaining_capacity_mwh.map(|v| v as i64),
                sample.full_capacity_mwh.map(|v| v as i64),
                sample.rate_mw.map(|v| v as i64),
                sample.voltage_mv.map(|v| v as i64),
                source_str(sample.source),
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Samples at or after `since_ts`, oldest first.
    pub fn battery_samples_since(&self, since_ts: i64) -> rusqlite::Result<Vec<BatterySample>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts, percent, power_source, charging, discharging, remaining_mwh, full_capacity_mwh, rate_mw, voltage_mv, source
             FROM battery_samples WHERE ts >= ?1 ORDER BY ts ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![since_ts], map_battery_row)?;
        rows.collect()
    }

    /// Most recent samples, oldest first in the returned vector.
    pub fn recent_battery_samples(&self, limit: u32) -> rusqlite::Result<Vec<BatterySample>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts, percent, power_source, charging, discharging, remaining_mwh, full_capacity_mwh, rate_mw, voltage_mv, source
             FROM (SELECT * FROM battery_samples ORDER BY ts DESC, id DESC LIMIT ?1)
             ORDER BY ts ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![limit as i64], map_battery_row)?;
        rows.collect()
    }

    pub fn battery_sample_count(&self) -> rusqlite::Result<i64> {
        self.conn
            .query_row("SELECT COUNT(*) FROM battery_samples", [], |r| r.get(0))
    }

    /// Timestamp of the first stored sample, if monitoring has recorded anything.
    pub fn monitoring_started_at(&self) -> rusqlite::Result<Option<i64>> {
        self.conn
            .query_row("SELECT MIN(ts) FROM battery_samples", [], |r| r.get(0))
    }

    /// Delete samples older than `cutoff_ts`. Returns the number of deleted rows.
    pub fn prune_battery_samples(&self, cutoff_ts: i64) -> rusqlite::Result<usize> {
        self.conn.execute(
            "DELETE FROM battery_samples WHERE ts < ?1",
            params![cutoff_ts],
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_clean_event(
        &self,
        timestamp: i64,
        freed_bytes: u64,
        before_available_bytes: u64,
        after_available_bytes: u64,
        duration_ms: u64,
        trigger: &str,
        areas: &str,
        ok: bool,
        failed_areas: u32,
        skipped_areas: u32,
    ) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO clean_events
             (ts, freed_bytes, before_available_bytes, after_available_bytes, duration_ms, trigger_kind, areas, ok, failed_areas, skipped_areas)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                timestamp,
                freed_bytes as i64,
                before_available_bytes as i64,
                after_available_bytes as i64,
                duration_ms as i64,
                trigger,
                areas,
                ok as i64,
                failed_areas as i64,
                skipped_areas as i64,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Recent clean events, newest first.
    pub fn clean_events(&self, limit: u32) -> rusqlite::Result<Vec<CleanEventRow>> {
        self.clean_events_page(limit, 0)
    }

    /// One page of clean events, newest first.
    pub fn clean_events_page(
        &self,
        limit: u32,
        offset: u32,
    ) -> rusqlite::Result<Vec<CleanEventRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts, freed_bytes, before_available_bytes, after_available_bytes, duration_ms, trigger_kind, areas, ok, failed_areas, skipped_areas
             FROM clean_events ORDER BY ts DESC, id DESC LIMIT ?1 OFFSET ?2",
        )?;
        let rows = stmt.query_map(params![limit as i64, offset as i64], map_clean_event_row)?;
        rows.collect()
    }

    pub fn last_clean_event(&self) -> rusqlite::Result<Option<CleanEventRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts, freed_bytes, before_available_bytes, after_available_bytes, duration_ms, trigger_kind, areas, ok, failed_areas, skipped_areas
             FROM clean_events ORDER BY ts DESC, id DESC LIMIT 1",
        )?;
        stmt.query_row([], map_clean_event_row).optional()
    }

    pub fn clean_event_count(&self) -> rusqlite::Result<i64> {
        self.conn
            .query_row("SELECT COUNT(*) FROM clean_events", [], |r| r.get(0))
    }

    /// Add active usage for one local day and app. Rows merge by day and
    /// executable key, so repeated writes never create duplicate app entries.
    pub fn add_app_usage(
        &self,
        day: &str,
        app_key: &str,
        app_name: &str,
        app_path: Option<&str>,
        duration_ms: i64,
    ) -> rusqlite::Result<()> {
        if duration_ms <= 0 {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO app_usage (day, app_key, app_name, app_path, duration_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(day, app_key) DO UPDATE SET
                 duration_ms = duration_ms + excluded.duration_ms,
                 app_name = excluded.app_name,
                 app_path = COALESCE(excluded.app_path, app_usage.app_path)",
            params![day, app_key, app_name, app_path, duration_ms],
        )?;
        Ok(())
    }

    /// Applications for one local day, largest usage first.
    pub fn app_usage_for_day(&self, day: &str) -> rusqlite::Result<Vec<AppUsageRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT day, app_key, app_name, app_path, duration_ms
             FROM app_usage WHERE day = ?1 AND duration_ms > 0
             ORDER BY duration_ms DESC, app_name ASC",
        )?;
        let rows = stmt.query_map(params![day], map_app_usage_row)?;
        rows.collect()
    }

    /// Total screen time per local day in an inclusive date range.
    pub fn daily_usage_totals(
        &self,
        from_day: &str,
        to_day: &str,
    ) -> rusqlite::Result<Vec<(String, i64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT day, SUM(duration_ms) FROM app_usage
             WHERE day >= ?1 AND day <= ?2
             GROUP BY day ORDER BY day ASC",
        )?;
        let rows = stmt.query_map(params![from_day, to_day], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?;
        rows.collect()
    }

    /// Total screen time for one local day in milliseconds.
    pub fn app_usage_day_total(&self, day: &str) -> rusqlite::Result<i64> {
        self.conn.query_row(
            "SELECT COALESCE(SUM(duration_ms), 0) FROM app_usage WHERE day = ?1",
            params![day],
            |r| r.get(0),
        )
    }

    /// Remove every screen-time record. Battery and optimizer history stay.
    pub fn clear_app_usage(&self) -> rusqlite::Result<usize> {
        self.conn.execute("DELETE FROM app_usage", [])
    }
}

fn map_app_usage_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AppUsageRow> {
    Ok(AppUsageRow {
        day: r.get(0)?,
        app_key: r.get(1)?,
        app_name: r.get(2)?,
        app_path: r.get(3)?,
        duration_ms: r.get::<_, i64>(4)?.max(0),
    })
}

fn source_str(source: BatterySource) -> &'static str {
    match source {
        BatterySource::WindowsPowerApi => "windows_power_api",
        BatterySource::BatteryDevice => "battery_device",
        BatterySource::Wmi => "wmi",
        BatterySource::Unavailable => "unavailable",
    }
}

fn source_from_str(s: &str) -> BatterySource {
    match s {
        "windows_power_api" => BatterySource::WindowsPowerApi,
        "battery_device" => BatterySource::BatteryDevice,
        "wmi" => BatterySource::Wmi,
        _ => BatterySource::Unavailable,
    }
}

fn map_battery_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<BatterySample> {
    let percent: Option<i64> = r.get(2)?;
    let power: String = r.get(3)?;
    let remaining: Option<i64> = r.get(6)?;
    let full: Option<i64> = r.get(7)?;
    let rate: Option<i64> = r.get(8)?;
    let voltage: Option<i64> = r.get(9)?;
    let source: String = r.get(10)?;
    Ok(BatterySample {
        id: r.get(0)?,
        timestamp: r.get(1)?,
        percent: percent.map(|p| p.clamp(0, 100) as u8),
        power_source: PowerSource::from_str(&power),
        charging: r.get::<_, i64>(4)? != 0,
        discharging: r.get::<_, i64>(5)? != 0,
        remaining_capacity_mwh: remaining.map(|v| v.max(0) as u32),
        full_capacity_mwh: full.map(|v| v.max(0) as u32),
        rate_mw: rate.map(|v| v.clamp(i32::MIN as i64, i32::MAX as i64) as i32),
        voltage_mv: voltage.map(|v| v.max(0).min(u32::MAX as i64) as u32),
        source: source_from_str(&source),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(ts: i64, pct: Option<u8>) -> BatterySample {
        BatterySample {
            id: 0,
            timestamp: ts,
            percent: pct,
            power_source: PowerSource::Battery,
            charging: false,
            discharging: true,
            remaining_capacity_mwh: Some(30_000),
            full_capacity_mwh: Some(50_000),
            rate_mw: Some(-9000),
            voltage_mv: Some(12_100),
            source: BatterySource::WindowsPowerApi,
        }
    }

    #[test]
    fn empty_database_has_no_invented_history() {
        let store = HistoryStore::open_in_memory().unwrap();
        assert_eq!(store.battery_sample_count().unwrap(), 0);
        assert_eq!(store.monitoring_started_at().unwrap(), None);
        assert!(store.battery_samples_since(0).unwrap().is_empty());
        assert!(store.last_clean_event().unwrap().is_none());
    }

    #[test]
    fn battery_samples_roundtrip_and_keep_unavailable_distinct() {
        let store = HistoryStore::open_in_memory().unwrap();
        store.insert_battery_sample(&sample(100, Some(0))).unwrap();
        store.insert_battery_sample(&sample(160, None)).unwrap();
        store.insert_battery_sample(&sample(220, Some(87))).unwrap();
        let rows = store.battery_samples_since(150).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].percent, None);
        assert_eq!(rows[0].power_source, PowerSource::Battery);
        assert_eq!(rows[0].rate_mw, Some(-9000));
        assert_eq!(rows[1].percent, Some(87));
        let all = store.battery_samples_since(0).unwrap();
        assert_eq!(all[0].percent, Some(0));
        assert_eq!(store.monitoring_started_at().unwrap(), Some(100));
        let recent = store.recent_battery_samples(2).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].timestamp, 160);
        assert_eq!(recent[1].timestamp, 220);
    }

    #[test]
    fn prune_removes_old_rows_only() {
        let store = HistoryStore::open_in_memory().unwrap();
        for ts in [100, 200, 300] {
            store.insert_battery_sample(&sample(ts, Some(50))).unwrap();
        }
        assert_eq!(store.prune_battery_samples(200).unwrap(), 1);
        let left = store.battery_samples_since(0).unwrap();
        assert_eq!(left.len(), 2);
        assert_eq!(left[0].timestamp, 200);
    }

    #[test]
    fn clean_events_roundtrip() {
        let store = HistoryStore::open_in_memory().unwrap();
        store
            .insert_clean_event(
                1000,
                512,
                2048,
                2560,
                120,
                "Manual",
                "Standby List",
                true,
                0,
                0,
            )
            .unwrap();
        store
            .insert_clean_event(
                2000,
                0,
                2560,
                2560,
                80,
                "Auto (interval)",
                "Combined Page List",
                false,
                1,
                2,
            )
            .unwrap();
        let all = store.clean_events(10).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].timestamp, 2000);
        assert!(!all[0].ok);
        assert_eq!(all[0].failed_areas, 1);
        assert_eq!(all[0].skipped_areas, 2);
        assert_eq!(all[1].freed_bytes, 512);
        let last = store.last_clean_event().unwrap().unwrap();
        assert_eq!(last.timestamp, 2000);
        assert_eq!(store.clean_event_count().unwrap(), 2);
        let page = store.clean_events_page(1, 1).unwrap();
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].timestamp, 1000);
    }

    #[test]
    fn older_clean_events_table_is_migrated() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE clean_events (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 ts INTEGER NOT NULL,
                 freed_bytes INTEGER NOT NULL,
                 before_available_bytes INTEGER NOT NULL,
                 after_available_bytes INTEGER NOT NULL,
                 duration_ms INTEGER NOT NULL,
                 trigger_kind TEXT NOT NULL,
                 areas TEXT NOT NULL,
                 ok INTEGER NOT NULL
             );
             INSERT INTO clean_events
                 (ts, freed_bytes, before_available_bytes, after_available_bytes, duration_ms, trigger_kind, areas, ok)
             VALUES (500, 1024, 100, 200, 50, 'Manual', 'Standby List', 1);",
        )
        .unwrap();
        let store = HistoryStore::init(conn).unwrap();
        let events = store.clean_events(10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].failed_areas, 0);
        assert_eq!(events[0].skipped_areas, 0);
    }

    #[test]
    fn app_usage_merges_ranks_and_clears() {
        let store = HistoryStore::open_in_memory().unwrap();
        store
            .add_app_usage(
                "2026-12-22",
                "code.exe",
                "Code",
                Some(r"C:\Apps\Code.exe"),
                600_000,
            )
            .unwrap();
        store
            .add_app_usage(
                "2026-12-22",
                "code.exe",
                "Code",
                Some(r"C:\Apps\Code.exe"),
                300_000,
            )
            .unwrap();
        store
            .add_app_usage(
                "2026-12-22",
                "chrome.exe",
                "Chrome",
                Some(r"C:\Apps\Chrome.exe"),
                1_200_000,
            )
            .unwrap();
        store
            .add_app_usage("2026-12-23", "notepad.exe", "Notepad", None, 60_000)
            .unwrap();

        let day = store.app_usage_for_day("2026-12-22").unwrap();
        assert_eq!(day.len(), 2);
        assert_eq!(day[0].app_key, "chrome.exe");
        assert_eq!(day[1].app_key, "code.exe");
        assert_eq!(day[1].duration_ms, 900_000);
        assert_eq!(store.app_usage_day_total("2026-12-22").unwrap(), 2_100_000);

        let totals = store
            .daily_usage_totals("2026-12-22", "2026-12-23")
            .unwrap();
        assert_eq!(
            totals,
            vec![
                ("2026-12-22".to_string(), 2_100_000),
                ("2026-12-23".to_string(), 60_000)
            ]
        );
        assert!(store.app_usage_for_day("2026-12-24").unwrap().is_empty());

        // Zero or negative writes are ignored.
        store
            .add_app_usage("2026-12-24", "code.exe", "Code", None, 0)
            .unwrap();
        store
            .add_app_usage("2026-12-24", "code.exe", "Code", None, -5)
            .unwrap();
        assert_eq!(store.app_usage_day_total("2026-12-24").unwrap(), 0);

        // Clearing removes screen time only.
        store.insert_battery_sample(&sample(100, Some(50))).unwrap();
        assert_eq!(store.clear_app_usage().unwrap(), 3);
        assert!(store.app_usage_for_day("2026-12-22").unwrap().is_empty());
        assert_eq!(store.battery_sample_count().unwrap(), 1);
    }
}
