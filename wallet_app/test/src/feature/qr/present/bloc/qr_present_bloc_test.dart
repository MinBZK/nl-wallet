import 'dart:async';

import 'package:bloc_test/bloc_test.dart';
import 'package:bluetooth/bluetooth.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/close_proximity/ble_connection_event.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/feature/qr/present/bloc/qr_present_bloc.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late MockStartCloseProximityDisclosureUseCase mockStartQrEngagementUseCase;
  late MockCancelSessionUseCase mockCancelSessionUseCase;
  late MockObserveCloseProximityConnectionUseCase mockObserveCloseProximityConnectionUseCase;
  late Bluetooth bluetooth;
  late StreamController<BleConnectionEvent> connectionEventController;
  late StreamController<bool> bluetoothStateController;

  setUp(() {
    mockStartQrEngagementUseCase = MockStartCloseProximityDisclosureUseCase();
    mockObserveCloseProximityConnectionUseCase = MockObserveCloseProximityConnectionUseCase();
    mockCancelSessionUseCase = MockCancelSessionUseCase();
    bluetooth = MockBluetooth();
    connectionEventController = StreamController<BleConnectionEvent>.broadcast();
    bluetoothStateController = StreamController<bool>();

    when(mockObserveCloseProximityConnectionUseCase.invoke()).thenAnswer((_) => connectionEventController.stream);
    when(bluetooth.observeEnabled()).thenAnswer((_) => bluetoothStateController.stream);
  });

  QrPresentBloc createBloc() {
    return QrPresentBloc(
      mockStartQrEngagementUseCase,
      mockObserveCloseProximityConnectionUseCase,
      mockCancelSessionUseCase,
      bluetooth,
    );
  }

  test('should have QrPresentInitial as initial state', () {
    final bloc = createBloc();

    expect(bloc.state, const QrPresentInitial());
  });

  blocTest<QrPresentBloc, QrPresentState>(
    'should emit [QrPresentInitial, QrPresentServerStarted] when QrPresentStartRequested is added and usecase succeeds',
    setUp: () {
      when(bluetooth.isEnabled()).thenAnswer((_) async => true);
      when(mockStartQrEngagementUseCase.invoke()).thenAnswer((_) async => const Result.success('qr_content'));
    },
    build: createBloc,
    act: (bloc) => bloc.add(const QrPresentStartRequested()),
    expect: () => [
      const QrPresentInitial(),
      const QrPresentServerStarted('qr_content'),
    ],
    verify: (_) {
      verify(mockStartQrEngagementUseCase.invoke()).called(1);
    },
  );

  blocTest<QrPresentBloc, QrPresentState>(
    'should emit [QrPresentInitial, QrPresentBluetoothDisabled] when bluetooth system setting is disabled',
    setUp: () {
      when(bluetooth.isEnabled()).thenAnswer((_) async => false);
    },
    build: createBloc,
    act: (bloc) => bloc.add(const QrPresentStartRequested()),
    expect: () => [
      const QrPresentInitial(),
      const QrPresentBluetoothDisabled(),
    ],
  );

  blocTest<QrPresentBloc, QrPresentState>(
    'should emit [QrPresentInitial, QrPresentError] when QrPresentStartRequested is added and usecase fails',
    setUp: () {
      when(bluetooth.isEnabled()).thenAnswer((_) async => true);
      when(mockStartQrEngagementUseCase.invoke()).thenAnswer(
        (_) async => const Result.error(GenericError('error', sourceError: 'error')),
      );
    },
    build: createBloc,
    act: (bloc) => bloc.add(const QrPresentStartRequested()),
    expect: () => [
      const QrPresentInitial(),
      const QrPresentError(GenericError('error', sourceError: 'error')),
    ],
    verify: (_) {
      verify(mockStartQrEngagementUseCase.invoke()).called(1);
    },
  );

  group('Connection Events', () {
    setUp(() {
      when(bluetooth.isEnabled()).thenAnswer((_) async => true);
      when(mockStartQrEngagementUseCase.invoke()).thenAnswer((_) async => const Result.success('qr_content'));
    });

    blocTest<QrPresentBloc, QrPresentState>(
      'should emit QrPresentConnected(deviceRequestReceived: false) when BleConnected is received',
      build: createBloc,
      act: (bloc) async {
        bloc.add(const QrPresentStartRequested());
        await bloc.stream.firstWhere((s) => s is QrPresentServerStarted);
        connectionEventController.add(const BleConnected());
      },
      expect: () => [
        const QrPresentInitial(),
        const QrPresentServerStarted('qr_content'),
        const QrPresentConnected(deviceRequestReceived: false),
      ],
    );

    blocTest<QrPresentBloc, QrPresentState>(
      'should emit QrPresentConnected(deviceRequestReceived: true) when BleDeviceRequestReceived is received',
      build: createBloc,
      act: (bloc) async {
        bloc.add(const QrPresentStartRequested());
        await bloc.stream.firstWhere((s) => s is QrPresentServerStarted);
        connectionEventController.add(const BleDeviceRequestReceived());
      },
      expect: () => [
        const QrPresentInitial(),
        const QrPresentServerStarted('qr_content'),
        const QrPresentConnected(deviceRequestReceived: true),
      ],
    );

    blocTest<QrPresentBloc, QrPresentState>(
      'should emit QrPresentConnectionFailed when BleDisconnected is received',
      build: createBloc,
      act: (bloc) async {
        bloc.add(const QrPresentStartRequested());
        await bloc.stream.firstWhere((s) => s is QrPresentServerStarted);
        connectionEventController.add(const BleDisconnected());
      },
      expect: () => [
        const QrPresentInitial(),
        const QrPresentServerStarted('qr_content'),
        const QrPresentConnectionFailed(),
      ],
    );

    blocTest<QrPresentBloc, QrPresentState>(
      'should emit QrPresentError when BleError is received',
      build: createBloc,
      act: (bloc) async {
        bloc.add(const QrPresentStartRequested());
        await bloc.stream.firstWhere((s) => s is QrPresentServerStarted);
        connectionEventController.add(const BleError(CoreGenericError('error', data: null)));
      },
      expect: () => [
        const QrPresentInitial(),
        const QrPresentServerStarted('qr_content'),
        const QrPresentError(GenericError('error', sourceError: CoreGenericError('error', data: null))),
      ],
    );
  });

  test('should cancel disclosure on stop request', () async {
    final bloc = createBloc();

    bloc.add(const QrPresentStopRequested());
    await Future.microtask(() {}); // Process event

    verify(mockCancelSessionUseCase.invoke()).called(1);
  });

  test('should cancel disclosure on missing permission and emit a generic error', () async {
    final bloc = createBloc();

    bloc.add(const QrPresentPermissionDenied());
    await Future.microtask(() {}); // Process event

    verify(mockCancelSessionUseCase.invoke()).called(1);

    expect(bloc.state, isA<QrPresentError>().having((it) => it.error, 'exposes generic error', isA<GenericError>()));
  });

  test('should cancel disclosure on bloc close', () async {
    final bloc = createBloc();

    await bloc.close();

    verify(mockCancelSessionUseCase.invoke()).called(1);
  });

  test('should not cancel disclosure on bloc close when state is connected and device request received', () async {
    final bloc = createBloc();

    bloc.add(const QrPresentEventReceived(BleDeviceRequestReceived()));
    await Future.microtask(() {}); // Process event

    expect(bloc.state, const QrPresentConnected(deviceRequestReceived: true));

    await bloc.close();

    verifyNever(mockCancelSessionUseCase.invoke());
  });

  group('Bluetooth state', () {
    blocTest<QrPresentBloc, QrPresentState>(
      'should stop the session when bluetooth is switched off while in QrPresentServerStarted',
      setUp: () => when(mockCancelSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null)),
      build: createBloc,
      seed: () => const QrPresentServerStarted('qr_content'),
      act: (bloc) => bluetoothStateController.add(false),
      expect: () => [const QrPresentConnectionFailed()],
      verify: (_) => verify(mockCancelSessionUseCase.invoke()).called(2),
    );

    blocTest<QrPresentBloc, QrPresentState>(
      'should start the session when bluetooth is switched on while in QrPresentBluetoothDisabled',
      setUp: () {
        when(bluetooth.isEnabled()).thenAnswer((_) async => true);
        when(mockStartQrEngagementUseCase.invoke()).thenAnswer((_) async => const Result.success('qr_content'));
      },
      build: createBloc,
      seed: () => const QrPresentBluetoothDisabled(),
      act: (bloc) => bluetoothStateController.add(true),
      expect: () => [
        const QrPresentInitial(),
        const QrPresentServerStarted('qr_content'),
      ],
      verify: (_) => verify(mockStartQrEngagementUseCase.invoke()).called(1),
    );

    blocTest<QrPresentBloc, QrPresentState>(
      'should stop the session only once when bluetooth reports off twice while in QrPresentServerStarted',
      setUp: () => when(mockCancelSessionUseCase.invoke()).thenAnswer((_) async => const Result.success(null)),
      build: createBloc,
      seed: () => const QrPresentServerStarted('qr_content'),
      act: (bloc) => bluetoothStateController
        ..add(false)
        ..add(false),
      expect: () => [const QrPresentConnectionFailed()],
      verify: (_) => verify(mockCancelSessionUseCase.invoke()).called(2),
    );

    blocTest<QrPresentBloc, QrPresentState>(
      'should do nothing when bluetooth is reported on while in QrPresentServerStarted',
      build: createBloc,
      seed: () => const QrPresentServerStarted('qr_content'),
      act: (bloc) => bluetoothStateController.add(true),
      expect: () => [],
    );

    blocTest<QrPresentBloc, QrPresentState>(
      'should do nothing when bluetooth is reported off while in QrPresentBluetoothDisabled',
      build: createBloc,
      seed: () => const QrPresentBluetoothDisabled(),
      act: (bloc) => bluetoothStateController.add(false),
      expect: () => [],
    );
  });
}
