import 'package:bloc_test/bloc_test.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import 'package:mockito/mockito.dart';
import 'package:permission_handler/permission_handler.dart';
import 'package:wallet/src/domain/model/navigation/navigation_request.dart';
import 'package:wallet/src/domain/model/permission/permission_check_result.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/feature/qr/scan/bloc/qr_scan_bloc.dart';

import '../../../../mocks/wallet_mocks.dart';

void main() {
  late MockDecodeQrUseCase decodeQrUseCase;
  late MockRequestPermissionUseCase requestPermissionUseCase;
  late MockMoveToReadyStateUseCase moveToReadyStateUseCase;

  setUp(() {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(
      const MethodChannel('vibration'),
      (MethodCall methodCall) {
        return null;
      },
    );
    decodeQrUseCase = MockDecodeQrUseCase();
    requestPermissionUseCase = MockRequestPermissionUseCase();
    moveToReadyStateUseCase = MockMoveToReadyStateUseCase();
  });

  blocTest(
    'ltc7 ltc16 ltc19 should have the initial state',
    build: () => QrScanBloc(decodeQrUseCase, requestPermissionUseCase, moveToReadyStateUseCase),
    verify: (bloc) {
      expect(bloc.state, QrScanInitial());
    },
  );

  blocTest(
    'ltc7 ltc16 ltc19 should emit the permission state when permission is not permanentlyDenied',
    setUp: () {
      when(
        requestPermissionUseCase.invoke([Permission.camera]),
      ).thenAnswer((_) async => const PermissionCheckResult(isGranted: false, isPermanentlyDenied: false));
    },
    build: () => QrScanBloc(decodeQrUseCase, requestPermissionUseCase, moveToReadyStateUseCase),
    act: (bloc) => bloc.add(const QrScanCheckPermission()),
    expect: () => [const QrScanNoPermission(permanentlyDenied: false)],
  );

  blocTest(
    'ltc7 ltc16 ltc19 should emit the permission state when permission is permanentlyDenied',
    setUp: () {
      when(
        requestPermissionUseCase.invoke([Permission.camera]),
      ).thenAnswer((_) async => const PermissionCheckResult(isGranted: false, isPermanentlyDenied: true));
    },
    build: () => QrScanBloc(decodeQrUseCase, requestPermissionUseCase, moveToReadyStateUseCase),
    act: (bloc) => bloc.add(const QrScanCheckPermission()),
    expect: () => [const QrScanNoPermission(permanentlyDenied: true)],
  );

  blocTest(
    'ltc7 ltc16 ltc19 should move the scanner to scanning when permission is granted',
    setUp: () {
      when(
        requestPermissionUseCase.invoke([Permission.camera]),
      ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
    },
    build: () => QrScanBloc(decodeQrUseCase, requestPermissionUseCase, moveToReadyStateUseCase),
    act: (bloc) => bloc.add(const QrScanCheckPermission()),
    expect: () => [QrScanScanning()],
  );

  blocTest(
    'ltc7 ltc16 ltc19 should move the scanner to scan failed when the scanner throws',
    setUp: () {
      when(
        requestPermissionUseCase.invoke([Permission.camera]),
      ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
      when(
        decodeQrUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.error(GenericError('', sourceError: 'test')));
    },
    build: () => QrScanBloc(decodeQrUseCase, requestPermissionUseCase, moveToReadyStateUseCase),
    act: (bloc) => bloc
      ..add(const QrScanCheckPermission())
      ..add(const QrScanCodeDetected(Barcode())),
    wait: const Duration(milliseconds: 100),
    expect: () => [QrScanScanning(), const QrScanLoading(), QrScanFailure()],
  );

  blocTest(
    'ltc7 ltc16 ltc19 should return an error when scanner moves to scan failed when scanner',
    setUp: () {
      when(
        requestPermissionUseCase.invoke([Permission.camera]),
      ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
      when(
        decodeQrUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.error(GenericError('', sourceError: 'test')));
    },
    build: () => QrScanBloc(decodeQrUseCase, requestPermissionUseCase, moveToReadyStateUseCase),
    act: (bloc) => bloc
      ..add(const QrScanCheckPermission())
      ..add(const QrScanCodeDetected(Barcode())),
    wait: const Duration(milliseconds: 100),
    expect: () => [QrScanScanning(), const QrScanLoading(), QrScanFailure()],
  );

  blocTest(
    'ltc7 ltc16 ltc19 should return a valid result when scanner moves to scan success when scanner',
    setUp: () {
      when(
        requestPermissionUseCase.invoke([Permission.camera]),
      ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
      when(
        decodeQrUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.success(GenericNavigationRequest('/destination')));
    },
    build: () => QrScanBloc(decodeQrUseCase, requestPermissionUseCase, moveToReadyStateUseCase),
    act: (bloc) => bloc
      ..add(const QrScanCheckPermission())
      ..add(const QrScanCodeDetected(Barcode())),
    wait: const Duration(milliseconds: 100),
    expect: () => [
      QrScanScanning(),
      const QrScanLoading(),
      const QrScanSuccess(GenericNavigationRequest('/destination')),
    ],
    verify: (_) {
      // Verify that the moveToReadyStateUseCase was called exactly once
      verify(moveToReadyStateUseCase.invoke()).called(1);
    },
  );

  blocTest(
    'ltc7 ltc16 ltc19 should only result in one decode attempt when triggering multiple scans (i.e. process one barcode at a time)',
    setUp: () {
      when(
        requestPermissionUseCase.invoke([Permission.camera]),
      ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
      when(
        decodeQrUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.success(GenericNavigationRequest('/destination')));
    },
    build: () => QrScanBloc(decodeQrUseCase, requestPermissionUseCase, moveToReadyStateUseCase),
    act: (bloc) => bloc
      ..add(const QrScanCheckPermission())
      ..add(const QrScanCodeDetected(Barcode(rawValue: 'a')))
      ..add(const QrScanCodeDetected(Barcode(rawValue: 'b')))
      ..add(const QrScanCodeDetected(Barcode(rawValue: 'c'))),
    wait: const Duration(milliseconds: 100),
    expect: () => [
      QrScanScanning(),
      const QrScanLoading(),
      const QrScanSuccess(GenericNavigationRequest('/destination')),
    ],
    verify: (bloc) => verify(decodeQrUseCase.invoke(any)).called(1),
  );

  blocTest(
    'ltc7 ltc16 ltc19 should allow the next uri to be decoded after resetting the scanner',
    setUp: () {
      when(
        requestPermissionUseCase.invoke([Permission.camera]),
      ).thenAnswer((_) async => const PermissionCheckResult(isGranted: true, isPermanentlyDenied: false));
      when(decodeQrUseCase.invoke(any)).thenAnswer((invocation) async {
        final Barcode barcode = invocation.positionalArguments.first;
        return Result.success(GenericNavigationRequest(barcode.rawValue!));
      });
    },
    build: () => QrScanBloc(decodeQrUseCase, requestPermissionUseCase, moveToReadyStateUseCase),
    act: (bloc) async {
      bloc
        ..add(const QrScanCheckPermission())
        ..add(const QrScanCodeDetected(Barcode(rawValue: 'a')));
      // Wait for initial Scan to be fully processed
      await Future.delayed(const Duration(milliseconds: 200));
      bloc
        ..add(const QrScanReset())
        ..add(const QrScanCodeDetected(Barcode(rawValue: 'b')));
    },
    wait: const Duration(milliseconds: 100),
    expect: () => [
      QrScanScanning(),
      const QrScanLoading(),
      const QrScanSuccess(GenericNavigationRequest('a')),
      QrScanInitial(),
      const QrScanLoading(),
      QrScanScanning(),
      const QrScanSuccess(GenericNavigationRequest('b')),
    ],
    verify: (bloc) => verify(decodeQrUseCase.invoke(any)).called(2),
  );
}
