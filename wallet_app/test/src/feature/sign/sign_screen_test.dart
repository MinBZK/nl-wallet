import 'dart:async';
import 'dart:ui';

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/usecase/sign/accept_sign_agreement_usecase.dart';
import 'package:wallet/src/feature/common/widget/centered_loading_indicator.dart';
import 'package:wallet/src/feature/error/error_page.dart';
import 'package:wallet/src/feature/organization/approve/organization_approve_page.dart';
import 'package:wallet/src/feature/pin/bloc/pin_bloc.dart';
import 'package:wallet/src/feature/sign/bloc/sign_bloc.dart';
import 'package:wallet/src/feature/sign/page/check_agreement_page.dart';
import 'package:wallet/src/feature/sign/page/confirm_agreement_page.dart';
import 'package:wallet/src/feature/sign/page/sign_confirm_pin_page.dart';
import 'package:wallet/src/feature/sign/page/sign_stopped_page.dart';
import 'package:wallet/src/feature/sign/page/sign_success_page.dart';
import 'package:wallet/src/feature/sign/sign_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mock_data.dart';
import '../../mocks/wallet_mocks.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/pin_validation_test_utils.dart';
import '../../test_util/test_utils.dart';
import '../pin/pin_page_test.dart';

class MockSignBloc extends MockBloc<SignEvent, SignState> implements SignBloc {}

void main() {
  group('goldens', () {
    testGoldens('SignLoadInProgress light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          const SignLoadInProgress(),
        ),
      );
      await screenMatchesGolden('load_in_progress.light');
    });

    testGoldens('SignCheckOrganization light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          SignCheckOrganization(relyingParty: WalletMockData.organization),
        ),
      );
      await screenMatchesGolden('check_organization.light');
    });

    testGoldens('SignCheckAgreement light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          SignCheckAgreement(
            relyingParty: WalletMockData.organization,
            trustProvider: WalletMockData.organization,
            document: WalletMockData.document,
          ),
        ),
      );
      await screenMatchesGolden('check_agreement.light');
    });

    testGoldens('SignConfirmPin light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        RepositoryProvider<AcceptSignAgreementUseCase>.value(
          value: MockAcceptSignAgreementUseCase(),
          child: const SignScreen()
              .withState<SignBloc, SignState>(
                MockSignBloc(),
                const SignConfirmPin(),
              )
              .withState<PinBloc, PinState>(
                MockPinBloc(),
                const PinEntryInProgress(0),
              ),
        ),
      );
      await screenMatchesGolden('provide_pin.light');
    });

    testGoldens('SignConfirmAgreement light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          SignConfirmAgreement(
            relyingParty: WalletMockData.organization,
            document: WalletMockData.document,
            trustProvider: WalletMockData.organization,
            requestedAttributes: [WalletMockData.textDataAttribute],
          ),
        ),
      );
      await screenMatchesGolden('confirm_agreement.light');
    });

    testGoldens('SignConfirmAgreement dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          SignConfirmAgreement(
            relyingParty: WalletMockData.organization,
            requestedAttributes: [WalletMockData.textDataAttribute],
            trustProvider: WalletMockData.organization,
            document: WalletMockData.document,
          ),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('confirm_agreement.dark');
    });

    testGoldens('SignSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          SignSuccess(relyingParty: WalletMockData.organization),
        ),
      );
      await screenMatchesGolden('success.light');
    });

    testGoldens('SignError light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          const SignError(),
        ),
      );
      await screenMatchesGolden('sign_error.light');
    });

    testGoldens('SignStopped light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          const SignStopped(),
        ),
      );
      await screenMatchesGolden('stopped.light');
    });
  });

  group('widgets', () {
    testWidgets('should show the continue cta when Sign is completed', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          SignSuccess(relyingParty: WalletMockData.organization),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.signSuccessPageCloseCta), findsOneWidget);
    });

    testWidgets('should render the SignSuccessPage for SignSuccess', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          SignSuccess(relyingParty: WalletMockData.organization),
        ),
      );
      expect(find.byType(SignSuccessPage), findsOneWidget);
    });

    testWidgets('should render a loader for the SignLoadInProgress state', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          const SignLoadInProgress(),
        ),
      );
      expect(find.byType(CenteredLoadingIndicator), findsOneWidget);
    });

    testWidgets('should render OrganizationApprovePage for the SignCheckOrganization state', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          SignCheckOrganization(relyingParty: WalletMockData.organization),
        ),
      );
      expect(find.byType(OrganizationApprovePage), findsOneWidget);
    });

    testWidgets('should render CheckAgreementPage for the SignCheckAgreement state', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          SignCheckAgreement(
            relyingParty: WalletMockData.organization,
            trustProvider: WalletMockData.organization,
            document: WalletMockData.document,
          ),
        ),
      );
      expect(find.byType(CheckAgreementPage), findsOneWidget);
    });

    testWidgets('should render ConfirmAgreementPage for the SignConfirmAgreement state', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          SignConfirmAgreement(
            relyingParty: WalletMockData.organization,
            trustProvider: WalletMockData.organization,
            document: WalletMockData.document,
            requestedAttributes: const [],
          ),
        ),
      );
      expect(find.byType(ConfirmAgreementPage), findsOneWidget);
    });

    testWidgets('should render SignConfirmPinPage for the SignConfirmPin state', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          const SignConfirmPin(),
        ),
        providers: [
          RepositoryProvider<PinBloc>(create: (_) => MockPinBloc()),
          RepositoryProvider<AcceptSignAgreementUseCase>(create: (_) => MockAcceptSignAgreementUseCase()),
        ],
      );
      expect(find.byType(SignConfirmPinPage), findsOneWidget);
    });

    testWidgets('should render SignGenericErrorPage for the SignError state', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          const SignError(),
        ),
      );
      expect(find.byType(ErrorPage), findsOneWidget);
    });

    testWidgets('should render SignStoppedPage for the SignStopped state', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(
          MockSignBloc(),
          const SignStopped(),
        ),
      );
      expect(find.byType(SignStoppedPage), findsOneWidget);
    });
  });

  group('pin validation', () {
    testWidgets('should prevent navigating back while the agreement is being signed', (tester) async {
      provideDummy<Result<String?>>(const Result.success(null));
      final useCase = MockAcceptSignAgreementUseCase();
      final completer = Completer<Result<String?>>();
      when(useCase.invoke(any)).thenAnswer((_) => completer.future);
      final bloc = MockSignBloc();
      await tester.pumpWidgetWithAppWrapper(
        const SignScreen().withState<SignBloc, SignState>(bloc, const SignConfirmPin()),
        providers: [RepositoryProvider<AcceptSignAgreementUseCase>.value(value: useCase)],
      );

      await verifyCanNotLeaveFlowDuringPinValidation(
        tester,
        bloc: bloc,
        backEvent: const SignBackPressed(),
        completeValidation: () async => completer.complete(const Result.success(null)),
      );
    });
  });
}
