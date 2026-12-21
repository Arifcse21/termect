use std::sync::mpsc::{channel, TryRecvError};
use std::time::{Duration, Instant};

use crate::stats::{self, StatsSnapshot};

use super::App;

impl App {
    /// Drain completed server-stat polls and schedule a fresh one for the
    /// active SSH/SFTP tab. Polling runs on a background thread and never
    /// touches the vault idle timer.
    pub fn poll_stats(&mut self) {
        for tab in self.tabs.iter_mut() {
            let outcome = match &tab.stats_rx {
                Some(rx) => match rx.try_recv() {
                    Ok(Ok(stats)) => Some(Some(stats)),
                    Ok(Err(_)) => Some(None),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => Some(None),
                },
                None => None,
            };
            if let Some(result) = outcome {
                tab.stats_rx = None;
                if let Some(stats) = result {
                    tab.stats = Some(StatsSnapshot {
                        stats,
                        fetched_at: Instant::now(),
                    });
                }
            }
        }

        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        if tab.ssh.is_none() || tab.stats_rx.is_some() || !tab.pane.is_alive() {
            return;
        }
        // Let the interactive SSH process establish the shared ControlMaster
        // before sending the first stats command.
        if tab.stats_last_poll.is_none() && tab.created.elapsed() < Duration::from_millis(750) {
            return;
        }
        let due = tab
            .stats_last_poll
            .map(|t| t.elapsed() >= stats::POLL_INTERVAL)
            .unwrap_or(true);
        if !due {
            return;
        }
        let Some(spec) = tab.ssh.clone() else {
            return;
        };
        let cfg = self.cfg.clone();
        let (tx, rx) = channel();
        tab.stats_rx = Some(rx);
        tab.stats_last_poll = Some(Instant::now());
        std::thread::spawn(move || {
            let result = stats::fetch_remote(&spec, &cfg);
            let _ = tx.send(result);
        });
    }
}
