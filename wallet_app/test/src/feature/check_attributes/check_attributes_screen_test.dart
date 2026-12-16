import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/feature/check_attributes/bloc/check_attributes_bloc.dart';
import 'package:wallet/src/feature/check_attributes/check_attributes_screen.dart';
import 'package:wallet/src/util/extension/string_extension.dart';

import '../../../wallet_app_test_widget.dart';
import '../../mocks/wallet_mock_data.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

class MockCheckAttributesBloc extends MockBloc<CheckAttributesEvent, CheckAttributesState>
    implements CheckAttributesBloc {}

void main() {
  group('goldens', () {
    testGoldens('ltc15 check attributes light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CheckAttributesScreen(
          onDataIncorrectPressed: () {},
        ).withState<CheckAttributesBloc, CheckAttributesState>(
          MockCheckAttributesBloc(),
          CheckAttributesSuccess(
            card: WalletMockData.card,
            attributes: WalletMockData.card.attributes,
          ),
        ),
      );
      await screenMatchesGolden('default.light');
    });

    testGoldens('ltc15 check multiple attributes light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CheckAttributesScreen(
          onDataIncorrectPressed: () {},
        ).withState<CheckAttributesBloc, CheckAttributesState>(
          MockCheckAttributesBloc(),
          CheckAttributesSuccess(
            card: WalletMockData.card,
            attributes: [
              WalletMockData.textDataAttribute,
              DataAttribute(
                key: '',
                label: 'bool'.untranslated,
                value: const BooleanValue(true),
              ),
              DataAttribute(
                key: '',
                label: 'number'.untranslated,
                value: const NumberValue(1337),
              ),
              DataAttribute(
                key: '',
                label: 'date'.untranslated,
                value: DateValue(DateTime(2025, 1, 2)),
              ),
              DataAttribute(
                key: '',
                label: 'null'.untranslated,
                value: NullValue(),
              ),
            ],
          ),
        ),
      );
      await screenMatchesGolden('multi.light');
    });

    testGoldens('ltc15 check attributes with alternatives - light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CheckAttributesScreen(
          onDataIncorrectPressed: () {},
          onAlternativeCardSelected: (_) {},
        ).withState<CheckAttributesBloc, CheckAttributesState>(
          MockCheckAttributesBloc(),
          CheckAttributesSuccess(
            card: WalletMockData.card,
            attributes: WalletMockData.card.attributes,
            alternatives: [WalletMockData.altCard],
          ),
        ),
      );
      await screenMatchesGolden('alternatives.light');
    });

    testGoldens('ltc15 check attributes dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CheckAttributesScreen(
          onDataIncorrectPressed: () {},
        ).withState<CheckAttributesBloc, CheckAttributesState>(
          MockCheckAttributesBloc(),
          CheckAttributesSuccess(
            card: WalletMockData.card,
            attributes: WalletMockData.card.attributes,
          ),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('default.dark');
    });
  });

  group('widgets', () {
    testWidgets('ltc15 should trigger the onDataIncorrect when pressed', (tester) async {
      bool isCalled = false;
      await tester.pumpWidgetWithAppWrapper(
        CheckAttributesScreen(
          onDataIncorrectPressed: () => isCalled = true,
        ).withState<CheckAttributesBloc, CheckAttributesState>(
          MockCheckAttributesBloc(),
          CheckAttributesSuccess(
            card: WalletMockData.card,
            attributes: WalletMockData.card.attributes,
          ),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;
      await tester.tap(find.text(l10n.checkAttributesScreenDataIncorrectCta));

      expect(isCalled, isTrue);
    });
  });
}
