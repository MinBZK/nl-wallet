import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/flow_progress.dart';
import 'package:wallet/src/feature/wallet/personalize/page/wallet_personalize_check_data_offering_page.dart';

import '../../../../../wallet_app_test_widget.dart';

void main() {
  final attributes = List.generate(
    25,
    (i) => DataAttribute.untranslated(key: 'key_$i', label: 'Label $i', value: StringValue('Value $i')),
  );

  Future<void> pumpPage(WidgetTester tester) => tester.pumpWidgetWithAppWrapper(
    WalletPersonalizeCheckDataOfferingPage(
      onAcceptPressed: () {},
      onRejectPressed: () {},
      attributes: attributes,
      progress: const FlowProgress(currentStep: 1, totalSteps: 2),
    ),
  );

  group('widgets', () {
    testWidgets('should build all attributes when a screen reader is enabled', (tester) async {
      tester.platformDispatcher.accessibilityFeaturesTestValue = const FakeAccessibilityFeatures(
        accessibleNavigation: true,
      );
      addTearDown(tester.platformDispatcher.clearAccessibilityFeaturesTestValue);

      await pumpPage(tester);

      expect(find.text('Value 24', skipOffstage: false), findsOneWidget);
    });

    testWidgets('should build attributes far below the fold lazily when no screen reader is enabled', (tester) async {
      await pumpPage(tester);

      expect(find.text('Value 24', skipOffstage: false), findsNothing);
    });
  });
}
