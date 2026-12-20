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
                 ok INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_clean_events_ts ON clean_events(ts);",
        )?;
        Ok(Self { conn })
    }

    /// Insert one battery sample. Returns the new row id.
    pub fn insert_battery_sample(&self, sample: &BatterySample) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO battery_samples
             (ts, percent, power_source, charging, discharging, remaining_mwh, full_capacity_mwh, rate_mw, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                sample.timestamp,
                sample.percent.map(|p| p as i64),
                sample.power_source.as_str(),
                sample.charging as i64,
                sample.discharging as i64,
                sample.remaining_capacity_mwh.map(|v| v as i64),
                sample.full_capacity_mwh.map(|v| v as i64),
                sample.rate_mw.map(|v| v as i64),
                source_str(sample.source),
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Samples at or after `since_ts`, oldest first.
    pub fn battery_samples_since(&self, since_ts: i64) -> rusqlite::Result<Vec<BatterySample>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts, percent, power_source, charging, discharging, remaining_mwh, full_capacity_mwh, rate_mw, source
             FROM battery_samples WHERE ts >= ?1 ORDER BY ts ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![since_ts], map_battery_row)?;
        rows.collect()
    }

    /// Most recent samples, oldest first in the returned vector.
    pub fn recent_battery_samples(&self, limit: u32) -> rusqlite::Result<Vec<BatterySample>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts, percent, power_source, charging, discharging, remaining_mwh, full_capacity_mwh, rate_mw, source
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
    ) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO clean_events
             (ts, freed_bytes, before_available_bytes, after_available_bytes, duration_ms, trigger_kind, areas, ok)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                timestamp,
                freed_bytes as i64,
                before_available_bytes as i64,
                after_available_bytes as i64,
                duration_ms as i64,
                trigger,
                areas,
                ok as i64,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Recent clean events, newest first.
    pub fn clean_events(&self, limit: u32) -> rusqlite::Result<Vec<CleanEventRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts, freed_bytes, before_available_bytes, after_available_bytes, duration_ms, trigger_kind, areas, ok
             FROM clean_events ORDER BY ts DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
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
            })
        })?;
        rows.collect()
    }

    pub fn last_clean_event(&self) -> rusqlite::Result<Option<CleanEventRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, ts, freed_bytes, before_available_bytes, after_available_bytes, duration_ms, trigger_kind, areas, ok
             FROM clean_events ORDER BY ts DESC, id DESC LIMIT 1",
        )?;
        stmt.query_row([], |r| {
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
            })
        })
        .optional()
    }

    pub fn clean_event_count(&self) -> rusqlite::Result<i64> {
        self.conn
            .query_row("SELECT COUNT(*) FROM clean_events", [], |r| r.get(0))
    }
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
    let source: String = r.get(9)?;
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
            .insert_clean_event(1000, 512, 2048, 2560, 120, "Manual", "Standby List", true)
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
            )
            .unwrap();
        let all = store.clean_events(10).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].timestamp, 2000);
        assert!(!all[0].ok);
        assert_eq!(all[1].freed_bytes, 512);
        let last = store.last_clean_event().unwrap().unwrap();
        assert_eq!(last.timestamp, 2000);
        assert_eq!(store.clean_event_count().unwrap(), 2);
    }
}
