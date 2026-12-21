use crate::db::{open_db, AppPaths};
use crate::error::AppResult;
use parking_lot::Mutex;
use rusqlite::Connection;
use std::sync::Arc;

pub struct AppState {
    pub paths: AppPaths,
    pub db: Mutex<Connection>,
}

impl AppState {
    pub fn new(app_data: &std::path::Path) -> AppResult<Arc<Self>> {
        let paths = AppPaths::resolve(app_data)?;
        let db = open_db(&paths.db)?;
        Ok(Arc::new(Self {
            paths,
            db: Mutex::new(db),
        }))
    }
}
