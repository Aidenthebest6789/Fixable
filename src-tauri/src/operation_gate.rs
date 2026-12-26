use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct OperationGate {
    state: Mutex<GateState>,
}
#[derive(Default)]
struct GateState {
    active: usize,
    update: bool,
}
pub struct Permit {
    gate: Arc<OperationGate>,
    update: bool,
}
impl OperationGate {
    pub fn work(self: &Arc<Self>) -> Result<Permit, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Maintenance state unavailable")?;
        if state.update {
            return Err("An update is being installed. Wait for Fixable to restart.".into());
        }
        state.active += 1;
        Ok(Permit {
            gate: self.clone(),
            update: false,
        })
    }
    pub fn update(self: &Arc<Self>) -> Result<Permit, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Maintenance state unavailable")?;
        if state.update {
            return Err("An update is already running.".into());
        }
        if state.active > 0 {
            return Err("Finish or cancel active scans, repairs and cleanup operations before installing an update.".into());
        }
        state.update = true;
        Ok(Permit {
            gate: self.clone(),
            update: true,
        })
    }
    pub fn updating(&self) -> bool {
        self.state.lock().map(|s| s.update).unwrap_or(true)
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        if let Ok(mut state) = self.gate.state.lock() {
            if self.update {
                state.update = false
            } else {
                state.active = state.active.saturating_sub(1)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks_update_until_work_finishes() {
        let g = Arc::new(OperationGate::default());
        let a = g.work().unwrap();
        let b = g.work().unwrap();
        assert!(g.update().is_err());
        drop(a);
        assert!(g.update().is_err());
        drop(b);
        assert!(g.update().is_ok());
    }
    #[test]
    fn blocks_new_work_and_duplicate_updater() {
        let g = Arc::new(OperationGate::default());
        let u = g.update().unwrap();
        assert!(g.updating());
        assert!(g.work().is_err());
        assert!(g.update().is_err());
        drop(u);
        assert!(!g.updating());
        assert!(g.work().is_ok());
    }
}
