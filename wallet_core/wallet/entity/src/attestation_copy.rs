use sea_orm::entity::prelude::*;
use uuid::Uuid;

use crate::compressed_blob::CompressedBlob;

#[sea_orm::model]
#[derive(Clone, Debug, Eq, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "attestation_copy")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub disclosure_count: u32,
    pub attestation_id: Uuid,
    pub key_identifier: String,
    pub status_list_url: Option<String>,
    pub status_list_index: Option<u32>,
    pub revocation_status: Option<String>,
    pub attestation: CompressedBlob,
    #[sea_orm(belongs_to, from = "attestation_id", to = "id")]
    pub parent_attestation: BelongsTo<super::attestation::Entity>,
}

impl ActiveModelBehavior for ActiveModel {}
