use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "SessionCreatedDto")]
pub struct SessionCreatedDto {
    #[ts(type = "string")]
    pub session_id: Uuid,
    #[ts(type = "number")]
    pub session_revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(rename = "SessionOverviewDto")]
pub struct SessionOverviewDto {
    #[ts(type = "string")]
    pub session_id: Uuid,
    #[ts(type = "number")]
    pub session_revision: u64,
    pub created_at_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DateProbeDto {
    pub booking_date: bill_domain::LocalDate,
}
