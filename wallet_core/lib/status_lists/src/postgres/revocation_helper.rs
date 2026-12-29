use derive_more::Constructor;
use sea_orm::DatabaseConnection;
use sea_orm::DerivePartialModel;
use sea_orm::EntityTrait;
use sea_orm::QueryFilter;
use token_status_list::status_list_service::RevocationError;
use uuid::Uuid;

use super::PostgresStatusListService;
use super::StatusListServiceError;
use crate::entity::attestation_batch;

#[derive(Debug, DerivePartialModel)]
#[sea_orm(entity = "attestation_batch::Entity")]
#[cfg_attr(feature = "test_api", derive(serde::Serialize, serde::Deserialize, utoipa::ToSchema))]
pub struct BatchIsRevoked {
    pub batch_id: Uuid,
    pub is_revoked: bool,
}

#[derive(Debug, Clone, Constructor)]
pub struct PostgresRevocationHelper {
    connection: DatabaseConnection,
}

impl PostgresRevocationHelper {
    pub fn from_status_list<K, R>(status_list_service: &PostgresStatusListService<K, R>) -> Self {
        Self {
            connection: status_list_service.connection.clone(),
        }
    }

    pub async fn get_attestation_batch(
        &self,
        batch_id: Uuid,
    ) -> Result<BatchIsRevoked, RevocationError<StatusListServiceError>> {
        attestation_batch::Entity::find()
            .filter(attestation_batch::COLUMN.batch_id.eq(batch_id))
            .into_partial_model()
            .one(&self.connection)
            .await
            .map_err(|error| RevocationError::InternalError(StatusListServiceError::Db(error)))?
            .ok_or_else(|| RevocationError::BatchIdNotFound(batch_id))
    }

    pub async fn list_attestation_batches(
        &self,
    ) -> Result<Vec<BatchIsRevoked>, RevocationError<StatusListServiceError>> {
        attestation_batch::Entity::find()
            .into_partial_model()
            .all(&self.connection)
            .await
            .map_err(|error| RevocationError::InternalError(StatusListServiceError::Db(error)))
    }
}
