use sea_orm::entity::prelude::*;

#[sea_orm::model]
#[derive(Clone, Debug, Eq, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "disclosure_event_attestation")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub disclosure_event_id: Uuid,
    pub attestation_id: Option<Uuid>,
    pub attestation_presentation: Json,
    #[sea_orm(belongs_to, from = "disclosure_event_id", to = "id", on_delete = "NoAction")]
    pub disclosure_event: BelongsTo<super::disclosure_event::Entity>,
    #[sea_orm(belongs_to, from = "attestation_id", to = "id", on_delete = "SetNull")]
    pub attestation: BelongsTo<Option<super::attestation::Entity>>,
}

impl ActiveModelBehavior for ActiveModel {}
