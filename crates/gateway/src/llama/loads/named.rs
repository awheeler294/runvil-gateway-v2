//! Finding the local model a caller names without loading anything: for
//! `GET /admin/status?model=` (S-10.24), named as S-9.11 says, a location
//! code taken back (S-3.11).

use super::Loads;
use crate::http::error::ApiError;

impl Loads {
    /// The name of the local model `given` names, as the Gateway knows
    /// it: a name the states know is answered without reading the disk
    /// (as [`Loads::progress`] does).
    pub(crate) async fn known(&self, given: &str) -> Result<String, ApiError> {
        if self.loader.models.state(given).is_some() {
            return Ok(given.to_owned());
        }
        Ok(self.find(Some(given)).await?.name)
    }
}
