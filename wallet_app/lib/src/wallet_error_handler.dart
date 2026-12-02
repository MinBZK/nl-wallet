import 'dart:async';
import 'dart:convert';

import 'package:flutter_rust_bridge/flutter_rust_bridge.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sentry_flutter/sentry_flutter.dart';

import 'feature/error/invariant/argument/invariant_error_screen_argument.dart';
import 'navigation/wallet_routes.dart';

/// Handles otherwise uncaught errors. Instead of crashing the app (the previous behaviour), these are
/// reported to Sentry and the user is navigated to the invariant error screen.
class WalletErrorHandler {
  /// Key that holds the [NavigatorState], used to navigate from this non-Widget context.
  final GlobalKey<NavigatorState> _navigatorKey;

  WalletErrorHandler(this._navigatorKey);

  /// Return true to indicate the exception has been handled
  bool handleError(Object error, StackTrace stack) {
    FlutterError.presentError(FlutterErrorDetails(exception: error, stack: stack));
    unawaited(_reportFatalDartErrorToSentry(error, stack));
    _navigateToInvariantError(error);
    return true;
  }

  void _navigateToInvariantError(Object error) {
    _navigatorKey.currentState?.pushNamedAndRemoveUntil(
      WalletRoutes.invariantErrorRoute,
      (route) => false,
      arguments: InvariantErrorScreenArgument(code: error.toString()).toJson(),
    );
  }
}

Future<void> _reportFatalDartErrorToSentry(Object error, StackTrace stack) async {
  if (!Sentry.isEnabled) return;

  await Sentry.captureEvent(
    createFatalDartErrorEvent(error),
    stackTrace: stack,
  );
}

@visibleForTesting
SentryEvent createFatalDartErrorEvent(Object error) {
  final mechanism = Mechanism(type: 'PlatformDispatcher.onError', handled: false);
  final diagnosticCode = _walletInitErrorCode(error);
  return SentryEvent(
    throwable: ThrowableMechanism(mechanism, error),
    level: SentryLevel.fatal,
    tags: diagnosticCode == null ? null : {'wallet.error_code': diagnosticCode},
  );
}

// These literal codes match WalletInitError's diagnostic data in flutter_api/src/errors.rs.
// Never forward arbitrary data or the error description to Sentry.
const _walletInitErrorCodes = {
  'init.configuration',
  'init.storage_path',
  'init.database.key_file.encryption',
  'init.database.key_file.io',
  'init.database.sql',
  'init.database',
  'init.http_client',
  'init.conflicting_sessions',
};

String? _walletInitErrorCode(Object error) {
  if (error is! AnyhowException) return null;

  try {
    final payload = jsonDecode(error.message);
    if (payload case {'type': 'Generic', 'data': {'diagnostic_code': final String code}}) {
      return _walletInitErrorCodes.contains(code) ? code : null;
    }
  } on FormatException {
    // Not every AnyhowException contains a serialized FlutterApiError.
  }
  return null;
}
