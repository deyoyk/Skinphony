use std::{sync::Arc, time::Instant};

use crate::service::SkinService;

#[derive(Clone)]
pub struct AppState {
    pub service: Arc<SkinService>,
    pub started: Instant,
}

impl AppState {
    pub fn new(service: Arc<SkinService>) -> Self {
        Self {
            started: Instant::now(),
            service,
        }
    }

    pub fn redis_enabled(&self) -> bool {
        self.service.redis_enabled()
    }

    pub fn redis_available(&self) -> bool {
        self.service.redis_available()
    }
}
