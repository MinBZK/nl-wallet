import 'package:bloc_test/bloc_test.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:provider/provider.dart';
import 'package:wallet/src/feature/common/widget/utility/pin_validation_status_provider.dart';
import 'package:wallet/src/feature/pin/bloc/pin_bloc.dart';
import 'package:wallet/src/feature/pin/widget/pin_validation_status_reporter.dart';

class TestPinBloc extends MockBloc<PinEvent, PinState> implements PinBloc {
  TestPinBloc(Stream<PinState> stream) {
    whenListen(this, stream, initialState: const PinEntryInProgress(0));
  }
}

void main() {
  late PinValidationStatus pinValidationStatus;

  setUp(() => pinValidationStatus = PinValidationStatus());

  Widget buildReporter(Stream<PinState> stream, {Key? key}) => BlocProvider<PinBloc>(
    key: key,
    create: (_) => TestPinBloc(stream),
    child: const PinValidationStatusReporter(child: SizedBox.shrink()),
  );

  Widget provide(Widget child) => ChangeNotifierProvider<PinValidationStatus>.value(
    value: pinValidationStatus,
    // Rebuilds on changes, to make sure notifying the listeners is allowed at that moment.
    child: Column(
      children: [
        Builder(builder: (context) => SizedBox(width: context.watch<PinValidationStatus>().isInProgress ? 1 : 0)),
        child,
      ],
    ),
  );

  testWidgets('should be active only while the pin is being validated', (tester) async {
    final statuses = <bool>[];
    pinValidationStatus.addListener(() => statuses.add(pinValidationStatus.isInProgress));

    final stream = Stream.fromIterable(const [
      PinEntryInProgress(5),
      PinValidateInProgress(),
      PinEntryInProgress(1),
      PinValidateInProgress(),
      PinValidateSuccess(),
    ]);
    await tester.pumpWidget(provide(buildReporter(stream)));
    await tester.pumpAndSettle();

    expect(statuses, [true, false, true, false]);
  });

  testWidgets('should become inactive when the reporter is removed', (tester) async {
    await tester.pumpWidget(provide(buildReporter(Stream.value(const PinValidateInProgress()))));
    await tester.pumpAndSettle();

    expect(pinValidationStatus.isInProgress, isTrue);

    await tester.pumpWidget(provide(const SizedBox.shrink()));
    expect(pinValidationStatus.isInProgress, isFalse);
  });

  testWidgets('should stay active when a previously active reporter is removed', (tester) async {
    final previous = buildReporter(Stream.value(const PinValidateInProgress()), key: const Key('previous'));
    final active = buildReporter(Stream.value(const PinValidateInProgress()), key: const Key('active'));
    await tester.pumpWidget(provide(Column(children: [previous])));
    await tester.pumpAndSettle();
    await tester.pumpWidget(provide(Column(children: [previous, active])));
    await tester.pumpAndSettle();

    await tester.pumpWidget(provide(Column(children: [active])));
    await tester.pump(); // Process the delayed report of the removed reporter

    expect(pinValidationStatus.isInProgress, isTrue);
  });

  testWidgets('should not throw when removed together with the provider', (tester) async {
    await tester.pumpWidget(
      PinValidationStatusProvider(builder: (_) => buildReporter(Stream.value(const PinValidateInProgress()))),
    );
    await tester.pumpAndSettle();
    await tester.pumpWidget(const SizedBox.shrink());
    await tester.pump();

    expect(tester.takeException(), isNull);
  });

  testWidgets('should not throw without a provider', (tester) async {
    await tester.pumpWidget(buildReporter(Stream.value(const PinValidateInProgress())));
    await tester.pumpAndSettle();

    expect(tester.takeException(), isNull);
  });
}
