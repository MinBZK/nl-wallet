import 'dart:convert';

import 'package:flutter_rust_bridge/flutter_rust_bridge.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:sentry_flutter/sentry_flutter.dart';
import 'package:wallet/src/navigation/wallet_routes.dart';
import 'package:wallet/src/wallet_error_handler.dart';

import 'mocks/wallet_mocks.dart';

void main() {
  late MockNavigatorKey navigatorKey;
  late MockNavigatorState navigatorState;
  late WalletErrorHandler handler;

  setUp(() {
    navigatorKey = MockNavigatorKey();
    navigatorState = MockNavigatorState();
    when(navigatorKey.currentState).thenReturn(navigatorState);
    when(
      navigatorState.pushNamedAndRemoveUntil(any, any, arguments: anyNamed('arguments')),
    ).thenAnswer((_) async => null);
    handler = WalletErrorHandler(navigatorKey);
  });

  test('handleError reports it as handled and navigates to the invariant error screen', () {
    final handled = handler.handleError(Exception('boom'), StackTrace.current);

    expect(handled, isTrue);
    verify(
      navigatorState.pushNamedAndRemoveUntil(
        WalletRoutes.invariantErrorRoute,
        any,
        arguments: anyNamed('arguments'),
      ),
    ).called(1);
  });

  test('marks fatal Dart error events as unhandled PlatformDispatcher errors', () {
    final error = Exception('boom');
    final event = createFatalDartErrorEvent(error);
    final throwableMechanism = event.throwableMechanism as ThrowableMechanism;

    expect(event.level, SentryLevel.fatal);
    expect(throwableMechanism.throwable, same(error));
    expect(throwableMechanism.mechanism.type, 'PlatformDispatcher.onError');
    expect(throwableMechanism.mechanism.handled, isFalse);
  });

  group('startup diagnostics', () {
    for (final code in [
      'init.configuration',
      'init.storage_path',
      'init.database.key_file.encryption',
      'init.database.key_file.io',
      'init.database.sql',
      'init.database',
      'init.http_client',
      'init.conflicting_sessions',
    ]) {
      test('adds the allowlisted code $code as the only tag', () {
        final error = AnyhowException(
          jsonEncode({
            'type': 'Generic',
            'description': 'private error for Anna de Vries',
            'data': {'diagnostic_code': code, 'path': '/private/Anna de Vries/wallet.key'},
          }),
        );

        expect(createFatalDartErrorEvent(error).tags, {'wallet.error_code': code});
      });
    }

    final invalidPayloads = <String, Object?>{
      'missing data': {'type': 'Generic'},
      'wrong error type': {
        'type': 'Networking',
        'data': {'diagnostic_code': 'init.database'},
      },
      'missing code': {'type': 'Generic', 'data': <String, dynamic>{}},
      'unknown code': {
        'type': 'Generic',
        'data': {'diagnostic_code': 'init.database.future_code'},
      },
      'code containing personal data': {
        'type': 'Generic',
        'data': {'diagnostic_code': 'init.database.key_file.encryption: Anna de Vries'},
      },
      'non-string code': {
        'type': 'Generic',
        'data': {'diagnostic_code': 123456789},
      },
      'null code': {
        'type': 'Generic',
        'data': {'diagnostic_code': null},
      },
      'wrong data shape': {'type': 'Generic', 'data': 'init.database'},
      'null payload': null,
      'list payload': ['init.database'],
      'string payload': 'init.database',
      'number payload': 123456789,
    };
    for (final entry in invalidPayloads.entries) {
      test('ignores ${entry.key} without interrupting error reporting', () {
        final error = AnyhowException(jsonEncode(entry.value));
        final event = createFatalDartErrorEvent(error);

        expect(event.tags, isNull);
        expect(event.level, SentryLevel.fatal);
      });
    }

    test('ignores malformed JSON without interrupting error reporting', () {
      final event = createFatalDartErrorEvent(AnyhowException('{private error for Anna de Vries'));

      expect(event.tags, isNull);
      expect(event.level, SentryLevel.fatal);
    });

    test('does not extract codes from other exception types', () {
      final error = Exception('{"type":"Generic","data":{"diagnostic_code":"init.database"}}');

      expect(createFatalDartErrorEvent(error).tags, isNull);
    });
  });

  test('navigates to the invariant error screen on every handled error', () {
    handler.handleError(Exception('first'), StackTrace.current);
    handler.handleError(Exception('second'), StackTrace.current);

    verify(
      navigatorState.pushNamedAndRemoveUntil(any, any, arguments: anyNamed('arguments')),
    ).called(2);
  });
}
