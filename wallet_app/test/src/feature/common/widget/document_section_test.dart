import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/widget/document_section.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../test_util/golden_utils.dart';

void main() {
  const kGoldenSize = Size(350, 128);

  group('goldens', () {
    testGoldens(
      'document section light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          DocumentSection(
            document: WalletMockData.document,
            organization: WalletMockData.organization,
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('document_section/default.light');
      },
    );
    testGoldens(
      'document section dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          DocumentSection(
            document: WalletMockData.document,
            organization: WalletMockData.organization,
          ),
          surfaceSize: kGoldenSize,
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('document_section/default.dark');
      },
    );
  });

  group('widgets', () {
    testWidgets('should show the widgets', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DocumentSection(
          document: WalletMockData.document,
          organization: WalletMockData.organization,
        ),
      );

      // Validate that the widget exists
      final titleFinder = find.text('Title');
      final orgNameFinder = find.text(WalletMockData.organization.displayName);
      final fileFinder = find.text(WalletMockData.document.fileName);

      expect(titleFinder, findsOneWidget);
      expect(orgNameFinder, findsOneWidget);
      expect(fileFinder, findsOneWidget);
    });
  });
}
