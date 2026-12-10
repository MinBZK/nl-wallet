import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/change_language/bloc/change_language_bloc.dart';
import 'package:wallet/src/feature/change_language/change_language_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../test_util/golden_utils.dart';

class MockChangeLanguageBloc extends MockBloc<ChangeLanguageEvent, ChangeLanguageState> implements ChangeLanguageBloc {}

void main() {
  const mockLanguages = [
    Language('English', Locale('en')),
    Language('Dutch', Locale('nl')),
    Language('Spanish', Locale('es')),
  ];

  group('goldens', () {
    testGoldens('ltc30 ChangeLanguageScreen light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const ChangeLanguageScreen().withState<ChangeLanguageBloc, ChangeLanguageState>(
          MockChangeLanguageBloc(),
          ChangeLanguageSuccess(availableLanguages: mockLanguages, selectedLocale: mockLanguages.first.locale),
        ),
      );
      await screenMatchesGolden('default.light');
    });

    testGoldens('ltc30 ChangeLanguageScreen dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const ChangeLanguageScreen().withState<ChangeLanguageBloc, ChangeLanguageState>(
          MockChangeLanguageBloc(),
          ChangeLanguageSuccess(availableLanguages: mockLanguages, selectedLocale: mockLanguages.first.locale),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('default.dark');
    });

    testGoldens('ltc30 Loading state light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const ChangeLanguageScreen().withState<ChangeLanguageBloc, ChangeLanguageState>(
          MockChangeLanguageBloc(),
          ChangeLanguageInitial(),
        ),
      );
      await screenMatchesGolden('loading.light');
    });
  });

  group('widgets', () {
    testWidgets('ltc30 should show the languages', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const ChangeLanguageScreen().withState<ChangeLanguageBloc, ChangeLanguageState>(
          MockChangeLanguageBloc(),
          ChangeLanguageSuccess(availableLanguages: mockLanguages, selectedLocale: mockLanguages.first.locale),
        ),
      );
      await tester.pumpAndSettle();

      // Validate that the widget exists
      for (final language in mockLanguages) {
        expect(find.text(language.name, findRichText: true), findsOneWidget);
      }
    });
  });
}
