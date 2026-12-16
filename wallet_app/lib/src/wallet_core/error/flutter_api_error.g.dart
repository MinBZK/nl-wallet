// GENERATED CODE - DO NOT MODIFY BY HAND

part of 'flutter_api_error.dart';

// **************************************************************************
// JsonSerializableGenerator
// **************************************************************************

_FlutterApiError _$FlutterApiErrorFromJson(Map<String, dynamic> json) => _FlutterApiError(
  type: $enumDecode(_$FlutterApiErrorTypeEnumMap, json['type']),
  description: json['description'] as String?,
  data: json['data'] as Map<String, dynamic>?,
);

Map<String, dynamic> _$FlutterApiErrorToJson(_FlutterApiError instance) => <String, dynamic>{
  'type': _$FlutterApiErrorTypeEnumMap[instance.type]!,
  'description': instance.description,
  'data': instance.data,
};

const _$FlutterApiErrorTypeEnumMap = {
  FlutterApiErrorType.generic: 'Generic',
  FlutterApiErrorType.server: 'Server',
  FlutterApiErrorType.networking: 'Networking',
  FlutterApiErrorType.walletState: 'WalletState',
  FlutterApiErrorType.hardwareKeyUnsupported: 'HardwareKeyUnsupported',
  FlutterApiErrorType.attestation: 'Attestation',
  FlutterApiErrorType.redirectUri: 'RedirectUri',
  FlutterApiErrorType.disclosureSourceMismatch: 'DisclosureSourceMismatch',
  FlutterApiErrorType.expiredSession: 'ExpiredSession',
  FlutterApiErrorType.cancelledSession: 'CancelledSession',
  FlutterApiErrorType.closeProximityDisconnected: 'CloseProximityDisconnected',
  FlutterApiErrorType.issuer: 'Issuer',
  FlutterApiErrorType.verifier: 'Verifier',
  FlutterApiErrorType.wrongIdentity: 'WrongIdentity',
  FlutterApiErrorType.authorizationDenied: 'AuthorizationDenied',
  FlutterApiErrorType.revoked: 'Revoked',
  FlutterApiErrorType.preAuthorizedCodeExpired: 'PreAuthorizedCodeExpired',
  FlutterApiErrorType.invalidTransactionCode: 'InvalidTransactionCode',
};
