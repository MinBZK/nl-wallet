use chrono::DateTime;
use chrono::Utc;
use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "issuance_event")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub timestamp: DateTime<Utc>,
    #[sea_orm(has_many)]
    pub issuance_event_attestations: HasMany<super::issuance_event_attestation::Entity>,
}

impl ActiveModelBehavior for ActiveModel {}
