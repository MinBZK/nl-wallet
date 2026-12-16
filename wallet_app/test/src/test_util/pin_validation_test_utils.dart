import 'dart:async';

import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mocktail/mocktail.dart' as mocktail;
import 'package:provider/single_child_widget.dart';
import 'package:wallet/src/feature/common/widget/button/icon/back_icon_button.dart';
import 'package:wallet/src/feature/common/widget/button/icon/close_icon_button.dart';
import 'package:wallet/src/feature/common/widget/button/list_button.dart';
import 'package:wallet/src/feature/pin/pin_page.dart';
import 'package:wallet/src/wallet_constants.dart';

import '../../wallet_app_test_widget.dart';

/// Verifies that the user can't leave a flow while its PIN is being validated, for flow screens where back navigates to
/// the previous step of the flow by adding [backEvent] to the screen's [bloc]. See [_verifyLeavingIsIgnored] for the
/// ways to leave that are tried.
///
/// Expects [tester] to show the screen with its [PinPage] visible and the PIN validation stubbed to never finish on its
/// own (e.g. a use case that returns the future of an uncompleted [Completer]).
///
/// The test then:
/// 1. Taps back and expects [backEvent], to make sure back works before validating.
/// 2. Enters a PIN, tries to leave the screen, and expects no [backEvent] and the screen to stay open.
/// 3. Calls [completeValidation], taps back and expects [backEvent] again.
///
/// Parameters:
/// - [bloc]: the screen's mocked bloc, used to verify which events the screen adds.
/// - [backEvent]: the event the screen adds to [bloc] when the user navigates back.
/// - [completeValidation]: finishes the stubbed validation (e.g. completes the [Completer]) and dismisses anything
///   shown as a result (e.g. an error dialog), so that the back button is visible again.
Future<void> verifyCanNotLeaveFlowDuringPinValidation<E>(
  WidgetTester tester, {
  required Bloc<E, Object?> bloc,
  required E backEvent,
  required Future<void> Function() completeValidation,
}) async {
  await tester.tap(find.byType(BackIconButton));
  mocktail.verify(() => bloc.add(backEvent)).called(1);

  await _enterPin(tester);

  await _verifyLeavingIsIgnored(tester);
  mocktail.verifyNever(() => bloc.add(backEvent));

  await completeValidation();
  await tester.pumpAndSettle();

  await tester.tap(find.byType(BackIconButton));
  mocktail.verify(() => bloc.add(backEvent)).called(1);
}

/// Verifies that the user can't leave a screen while its PIN is being validated, for screens that close on back. See
/// [_verifyLeavingIsIgnored] for the ways to leave that are tried.
///
/// Expects [tester] to show the screen on top of another route (see [pumpScreenOnTopOfRoute]) with its [PinPage]
/// visible and the PIN validation stubbed to never finish on its own (e.g. a use case that returns the future of an
/// uncompleted [Completer]).
///
/// The test then:
/// 1. Enters a PIN, tries to leave the screen, and expects it to stay open.
/// 2. Calls [completeValidation], triggers system back and expects the screen to close.
///
/// Parameters:
/// - [completeValidation]: finishes the stubbed validation (e.g. completes the [Completer]) and dismisses anything
///   shown as a result (e.g. an error dialog), so that the screen can be closed again.
Future<void> verifyCanNotLeaveScreenDuringPinValidation(
  WidgetTester tester, {
  required Future<void> Function() completeValidation,
}) async {
  await _enterPin(tester);

  final route = ModalRoute.of(tester.element(find.byType(PinPage)))!;
  await _verifyLeavingIsIgnored(tester);

  await completeValidation();
  await tester.pumpAndSettle();

  await tester.binding.handlePopRoute();
  await tester.pump();
  expect(route.isCurrent, isFalse, reason: 'The screen should close once the validation completed');
}

/// Pumps [screen] on top of an empty route, so that closing the screen can be verified.
Future<void> pumpScreenOnTopOfRoute(WidgetTester tester, Widget screen, {List<SingleChildWidget>? providers}) async {
  final navigatorKey = GlobalKey<NavigatorState>();
  await tester.pumpWidgetWithAppWrapper(const SizedBox.shrink(), navigatorKey: navigatorKey, providers: providers);
  unawaited(navigatorKey.currentState!.push(MaterialPageRoute<void>(builder: (_) => screen)));
  await tester.pumpAndSettle();
}

Future<void> _enterPin(WidgetTester tester) async {
  for (var i = 0; i < kPinDigits; i++) {
    await tester.tap(find.byKey(const Key('keyboardDigitKey#1')));
    await tester.pump();
  }
  await tester.pump(kDefaultAnimationDuration);
}

/// Tries to leave the screen through system back, the back button, the close button (if any) and the forgot PIN button,
/// and verifies that each attempt is ignored: the screen stays the current route and no (stop) sheet is shown.
Future<void> _verifyLeavingIsIgnored(WidgetTester tester) async {
  final route = ModalRoute.of(tester.element(find.byType(PinPage)))!;
  final attempts = <String, Future<void> Function()>{
    'system back': () => tester.binding.handlePopRoute(),
    'back button': () => tester.tap(find.byType(BackIconButton), warnIfMissed: false),
    if (find.byType(CloseIconButton).evaluate().isNotEmpty)
      'close button': () => tester.tap(find.byType(CloseIconButton), warnIfMissed: false),
    'forgot PIN button': () => tester.tap(
      find.descendant(of: find.byType(PinPage), matching: find.byType(ListButton)),
      warnIfMissed: false,
    ),
  };
  for (final MapEntry(key: name, value: attempt) in attempts.entries) {
    await attempt();
    await tester.pump(kDefaultAnimationDuration);
    expect(route.isCurrent, isTrue, reason: 'The $name should not leave the screen while the PIN is being validated');
    expect(find.byType(BottomSheet), findsNothing, reason: 'The $name should not show a sheet during validation');
  }
}
