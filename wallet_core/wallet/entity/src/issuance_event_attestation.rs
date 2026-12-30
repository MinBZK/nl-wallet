use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, Eq, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "issuance_event_attestation")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub issuance_event_id: Uuid,
    pub attestation_id: Option<Uuid>,
    pub attestation_presentation: Json,
    pub renewed: bool,
    #[sea_orm(belongs_to, from = "issuance_event_id", to = "id")]
    pub issuance_event: BelongsTo<super::issuance_event::Entity>,
    #[sea_orm(belongs_to, from = "attestation_id", to = "id")]
    pub attestation: BelongsTo<Option<super::attestation::Entity>>,
}

impl ActiveModelBehavior for ActiveModel {}
