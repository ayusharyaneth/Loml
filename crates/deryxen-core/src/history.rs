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

/// One stored wireless device battery sample.
#[derive(Clone, Debug, PartialEq)]
pub struct WirelessSample {
    pub device_id: String,
    pub ts: i64,
    pub percent: Option<u8>,
    pub charging: bool,
    pub connected: bool,
}

/// One charging session for a wireless device. A session is opened when a
/// charging sample arrives and closed when charging stops or the device leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct ChargingSession {
    pub id: i64,
    pub device_id: String,
    pub start_ts: i64,
    pub end_ts: Option<i64>,
    pub start_percent: Option<u8>,
    pub end_percent: Option<u8>,
    /// True when charging ended at 100%.
    pub completed: bool,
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
             CREATE INDEX IF NOT EXISTS idx_clean_events_ts ON clean_events(ts);
             CREATE TABLE IF NOT EXISTS wireless_samples (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 device_id TEXT NOT NULL,
                 ts INTEGER NOT NULL,
                 percent INTEGER,
                 charging INTEGER NOT NULL,
                 connected INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_wireless_samples_device_ts ON wireless_samples(device_id, ts);
             CREATE INDEX IF NOT EXISTS idx_wireless_samples_ts ON wireless_samples(ts);
             CREATE TABLE IF NOT EXISTS wireless_charging (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 device_id TEXT NOT NULL,
                 start_ts INTEGER NOT NULL,
                 end_ts INTEGER,
                 start_percent INTEGER,
                 end_percent INTEGER,
                 completed INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS idx_wireless_charging_device ON wireless_charging(device_id, start_ts);",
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

    // -- Wireless device history -------------------------------------------

    /// Insert one wireless battery sample.
    pub fn insert_wireless_sample(&self, sample: &WirelessSample) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO wireless_samples (device_id, ts, percent, charging, connected)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                sample.device_id,
                sample.ts,
                sample.percent.map(|p| p as i64),
                sample.charging as i64,
                sample.connected as i64,
            ],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Samples for one device at or after `since_ts`, oldest first.
    pub fn wireless_samples_since(
        &self,
        device_id: &str,
        since_ts: i64,
    ) -> rusqlite::Result<Vec<WirelessSample>> {
        let mut stmt = self.conn.prepare(
            "SELECT device_id, ts, percent, charging, connected
             FROM wireless_samples WHERE device_id = ?1 AND ts >= ?2
             ORDER BY ts ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![device_id, since_ts], map_wireless_sample)?;
        rows.collect()
    }

    /// Most recent samples for one device (oldest first in the result).
    pub fn recent_wireless_samples(
        &self,
        device_id: &str,
        limit: u32,
    ) -> rusqlite::Result<Vec<WirelessSample>> {
        let mut stmt = self.conn.prepare(
            "SELECT device_id, ts, percent, charging, connected FROM (
                 SELECT * FROM wireless_samples WHERE device_id = ?1
                 ORDER BY ts DESC, id DESC LIMIT ?2
             ) ORDER BY ts ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![device_id, limit as i64], map_wireless_sample)?;
        rows.collect()
    }

    /// Latest stored sample for one device, if any.
    pub fn last_wireless_sample(
        &self,
        device_id: &str,
    ) -> rusqlite::Result<Option<WirelessSample>> {
        let mut stmt = self.conn.prepare(
            "SELECT device_id, ts, percent, charging, connected
             FROM wireless_samples WHERE device_id = ?1 ORDER BY ts DESC, id DESC LIMIT 1",
        )?;
        stmt.query_row(params![device_id], map_wireless_sample)
            .optional()
    }

    pub fn wireless_sample_count(&self) -> rusqlite::Result<i64> {
        self.conn
            .query_row("SELECT COUNT(*) FROM wireless_samples", [], |r| r.get(0))
    }

    /// Delete wireless samples older than `cutoff_ts`, and closed charging
    /// sessions that ended before it. Returns the number of deleted samples.
    pub fn prune_wireless_samples(&self, cutoff_ts: i64) -> rusqlite::Result<usize> {
        let samples = self.conn.execute(
            "DELETE FROM wireless_samples WHERE ts < ?1",
            params![cutoff_ts],
        )?;
        self.conn.execute(
            "DELETE FROM wireless_charging WHERE end_ts IS NOT NULL AND end_ts < ?1",
            params![cutoff_ts],
        )?;
        Ok(samples)
    }

    /// Delete all wireless history for one device. It is not recreated unless
    /// the device is seen again.
    pub fn clear_wireless_device(&self, device_id: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "DELETE FROM wireless_samples WHERE device_id = ?1",
            params![device_id],
        )?;
        self.conn.execute(
            "DELETE FROM wireless_charging WHERE device_id = ?1",
            params![device_id],
        )?;
        Ok(())
    }

    /// Clear all wireless history.
    pub fn clear_all_wireless_history(&self) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM wireless_samples", [])?;
        self.conn.execute("DELETE FROM wireless_charging", [])?;
        Ok(())
    }

    /// The open charging session for a device, if one exists.
    pub fn open_charging_session(
        &self,
        device_id: &str,
    ) -> rusqlite::Result<Option<ChargingSession>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, device_id, start_ts, end_ts, start_percent, end_percent, completed
             FROM wireless_charging WHERE device_id = ?1 AND end_ts IS NULL
             ORDER BY start_ts DESC, id DESC LIMIT 1",
        )?;
        stmt.query_row(params![device_id], map_charging_session)
            .optional()
    }

    /// Open a charging session at `ts`.
    pub fn start_charging_session(
        &self,
        device_id: &str,
        ts: i64,
        start_percent: Option<u8>,
    ) -> rusqlite::Result<i64> {
        self.conn.execute(
            "INSERT INTO wireless_charging (device_id, start_ts, start_percent, completed)
             VALUES (?1, ?2, ?3, 0)",
            params![device_id, ts, start_percent.map(|p| p as i64)],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Close one charging session.
    pub fn finish_charging_session(
        &self,
        id: i64,
        end_ts: i64,
        end_percent: Option<u8>,
        completed: bool,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE wireless_charging
             SET end_ts = ?2, end_percent = ?3, completed = ?4
             WHERE id = ?1",
            params![id, end_ts, end_percent.map(|p| p as i64), completed as i64],
        )?;
        Ok(())
    }

    /// Charging sessions for a device, newest first.
    pub fn charging_sessions(
        &self,
        device_id: &str,
        limit: u32,
    ) -> rusqlite::Result<Vec<ChargingSession>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, device_id, start_ts, end_ts, start_percent, end_percent, completed
             FROM wireless_charging WHERE device_id = ?1
             ORDER BY start_ts DESC, id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![device_id, limit as i64], map_charging_session)?;
        rows.collect()
    }
}

fn map_wireless_sample(r: &rusqlite::Row<'_>) -> rusqlite::Result<WirelessSample> {
    let percent: Option<i64> = r.get(2)?;
    Ok(WirelessSample {
        device_id: r.get(0)?,
        ts: r.get(1)?,
        percent: percent.map(|p| p.clamp(0, 100) as u8),
        charging: r.get::<_, i64>(3)? != 0,
        connected: r.get::<_, i64>(4)? != 0,
    })
}

fn map_charging_session(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChargingSession> {
    let end_percent: Option<i64> = r.get(5)?;
    Ok(ChargingSession {
        id: r.get(0)?,
        device_id: r.get(1)?,
        start_ts: r.get(2)?,
        end_ts: r.get(3)?,
        start_percent: r.get::<_, Option<i64>>(4)?.map(|p| p.clamp(0, 100) as u8),
        end_percent: end_percent.map(|p| p.clamp(0, 100) as u8),
        completed: r.get::<_, i64>(6)? != 0,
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

    fn ws(device: &str, ts: i64, pct: Option<u8>, charging: bool) -> WirelessSample {
        WirelessSample {
            device_id: device.to_string(),
            ts,
            percent: pct,
            charging,
            connected: true,
        }
    }

    #[test]
    fn wireless_samples_persist_per_device_and_survive_reopen() {
        let dir =
            std::env::temp_dir().join(format!("deryxen_wireless_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("history.db");
        {
            let store = HistoryStore::open(&path).unwrap();
            store
                .insert_wireless_sample(&ws("logi:unit:AA", 100, Some(90), false))
                .unwrap();
            store
                .insert_wireless_sample(&ws("razer:0290", 100, Some(55), false))
                .unwrap();
            store
                .insert_wireless_sample(&ws("logi:unit:AA", 160, Some(80), false))
                .unwrap();
            store
                .insert_wireless_sample(&ws("logi:unit:AA", 220, None, false))
                .unwrap();
            assert_eq!(store.wireless_sample_count().unwrap(), 4);
        }
        // Reopen: history is stored on disk, not only in memory.
        let store = HistoryStore::open(&path).unwrap();
        let logi = store.wireless_samples_since("logi:unit:AA", 0).unwrap();
        assert_eq!(logi.len(), 3);
        assert_eq!(logi[0].percent, Some(90));
        assert_eq!(logi[2].percent, None);
        assert!(!logi[0].charging);
        let razer = store.wireless_samples_since("razer:0290", 0).unwrap();
        assert_eq!(razer.len(), 1);
        assert_eq!(
            store
                .recent_wireless_samples("logi:unit:AA", 2)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            store
                .last_wireless_sample("razer:0290")
                .unwrap()
                .unwrap()
                .percent,
            Some(55)
        );
        assert!(store.last_wireless_sample("missing").unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wireless_history_retention_and_device_clear_and_clear_all() {
        let store = HistoryStore::open_in_memory().unwrap();
        for ts in [100, 200, 300, 400] {
            store
                .insert_wireless_sample(&ws("m", ts, Some(50), false))
                .unwrap();
        }
        store
            .insert_wireless_sample(&ws("k", 350, Some(70), false))
            .unwrap();
        let sid = store.start_charging_session("m", 150, Some(40)).unwrap();
        store
            .finish_charging_session(sid, 250, Some(80), false)
            .unwrap();
        store.start_charging_session("m", 380, Some(90)).unwrap();

        // Cutoff between 200 and 300 removes two old samples and the old closed
        // session, but keeps the open session.
        assert_eq!(store.prune_wireless_samples(300).unwrap(), 2);
        assert_eq!(store.wireless_samples_since("m", 0).unwrap().len(), 2);
        assert_eq!(store.wireless_samples_since("k", 0).unwrap().len(), 1);
        assert!(store.open_charging_session("m").unwrap().is_some());
        assert_eq!(store.charging_sessions("m", 10).unwrap().len(), 1);

        store.clear_wireless_device("m").unwrap();
        assert!(store.wireless_samples_since("m", 0).unwrap().is_empty());
        assert!(store.charging_sessions("m", 10).unwrap().is_empty());
        assert_eq!(store.wireless_samples_since("k", 0).unwrap().len(), 1);

        store.clear_all_wireless_history().unwrap();
        assert_eq!(store.wireless_sample_count().unwrap(), 0);
        assert!(store.charging_sessions("k", 10).unwrap().is_empty());
        // Main battery history is separate and untouched by wireless clears.
        store.insert_battery_sample(&sample(100, Some(50))).unwrap();
        store.clear_all_wireless_history().unwrap();
        assert_eq!(store.battery_sample_count().unwrap(), 1);
    }

    #[test]
    fn charging_sessions_open_close_and_completion() {
        let store = HistoryStore::open_in_memory().unwrap();
        assert!(store.open_charging_session("mouse").unwrap().is_none());
        let id = store
            .start_charging_session("mouse", 1000, Some(20))
            .unwrap();
        let open = store.open_charging_session("mouse").unwrap().unwrap();
        assert_eq!(open.id, id);
        assert_eq!(open.start_percent, Some(20));
        assert_eq!(open.end_ts, None);
        assert!(!open.completed);

        store
            .finish_charging_session(id, 4600, Some(100), true)
            .unwrap();
        assert!(store.open_charging_session("mouse").unwrap().is_none());
        let sessions = store.charging_sessions("mouse", 10).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].end_ts, Some(4600));
        assert_eq!(sessions[0].end_percent, Some(100));
        assert!(sessions[0].completed);

        // A second session is listed newest first.
        let second = store
            .start_charging_session("mouse", 9000, Some(10))
            .unwrap();
        store
            .finish_charging_session(second, 9500, Some(30), false)
            .unwrap();
        let sessions = store.charging_sessions("mouse", 10).unwrap();
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].start_ts, 9000);
        assert!(!sessions[0].completed);
    }
}
