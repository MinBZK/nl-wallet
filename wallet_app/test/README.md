# Writing tests for wallet_app

Conventions for everything under `wallet_app/test/`. They are checked by
`dart run tool/lint_tests.dart` (rules marked **[lint]**); rules marked
**[guidance]** apply to new and touched tests. A marker on a heading covers the whole section.

## Running

```bash
flutter test --exclude-tags=golden   # unit & widget tests
flutter test --tags=golden           # golden (snapshot) tests, see Goldens below
dart run tool/lint_tests.dart        # check the conventions below
```

### Goldens

Goldens catch unexpected UI changes and check accessibility across orientation, text scaling and theme. They are slow,
so cover only a screen's key states.

Renders differ per host, so CI verifies goldens on macOS (`test-flutter-ui` in `deploy/gitlab/flutter.yml`). To
regenerate locally, match that runner: the Flutter version from `.fvmrc`, the same macOS major version (see
`deploy/macos-image/wallet.pkr.hcl`) and font smoothing off:

```bash
defaults -currentHost write -g AppleFontSmoothing -int 0
fvm flutter test --tags=golden --update-goldens [path/to/screen_test.dart]
```

On a different macOS major version, take the CI renders instead: download the `test-flutter-ui` job artifacts and run
`scripts/update-goldens.sh <artifacts.zip>`, which copies them over the failing goldens.

## 1. File layout **[guidance]**

- The file mirrors its `lib/` path with a `_test.dart` suffix:
  `lib/src/feature/help/help_overview_screen.dart` →
  `test/src/feature/help/help_overview_screen_test.dart`.
- One subject under test per file.
- Order inside `main()`: `late` variables, `setUp` / `tearDown`, then tests / `group`s.

## 2. Groups

- The file is the subject, so **do not wrap the whole file in a group** **[lint]**.
- Use `group` only to split by method or scenario: `group('invoke', …)` **[guidance]**.
- Screen / widget tests use exactly two top-level groups: `group('widgets', …)` and
  `group('goldens', …)` **[guidance]**.
- No empty `setUp(() {})` **[lint]**.

## 3. Test names **[lint]**

`test`, `testWidgets` and `blocTest` names read as sentences:

```
should <behaviour>[ when <condition>]
```

- Describe the outcome, not the implementation: `should emit Success when locales load`.
- **LTC IDs stay as a leading token** and are never removed or renamed: `ltc23 should filter duplicate PID events`.
  The docs build (`wallet_docs/_ext/ltc_linker.py`) scans for `LTC<number>` to prove use-case coverage.

`testGoldens` names:

```
[ltcNN ]<Subject> <state> <light|dark>[ - landscape]
```

`testGoldens` names are unique within a file, e.g. `HelpOverviewScreen light` or
`ltc24 DashboardLoadSuccess VersionStateWarn light - landscape`.

## 4. Test body

- Arrange, act, assert, separated by blank lines. When two or more statements precede the first assertion (`expect`,
  `verify`, `screenMatchesGolden`, …), a blank line goes directly above it, or above its comment **[lint]**.
- Don't mark the sections with `// Arrange`, `// Act`, `// Assert` (or Given/When/Then) comments **[lint]**.
- Put shared setup in `setUp`; only test-specific stubs go inside the test **[guidance]**.

## 5. Assertions **[guidance]**

- `expect` for state and values.
- `verify` only for interactions that matter (side effects).
- `expectLater` only for streams and futures.

## 6. Fixtures and mocks **[guidance]**

- Prefer `WalletMockData` and the shared mocks over per-file fakes when an equivalent exists.
- Add new mocks to `test/src/mocks/wallet_mocks.dart` and regenerate them with
  `dart run build_runner build --delete-conflicting-outputs`. Mock blocs (`MockBloc` subclasses) are the exception:
  declare them in the test file that uses them.

## 7. Screen tests and async **[guidance]**

- Screen tests use a mocked bloc (`MockBloc` from `bloc_test`) with the state set through `withState`, never a real
  bloc. See `feature/biometric_settings/biometric_settings_screen_test.dart`.
- Find texts through the localizations, not literals: `final l10n = await TestUtils.englishLocalizations;` then
  `find.text(l10n.generalOkCta)`.
- Use `await pumpEventQueue()` to let pending async work finish, not `Future.delayed`. Only code that waits on a real
  timer (a debounce or timeout) needs `Future.delayed` with that duration.

## 8. `blocTest`

Key order: `setUp`, `build`, `seed`, `act`, `wait`, `expect`, `verify`, `errors`, `tearDown` **[lint]**.

**[guidance]** `build` creates the bloc fresh: `build: () => PinBloc(useCase)`. When the bloc needs many dependencies,
or plain `test`s need it too, add a `createBloc()` helper in `main()` and use `build: createBloc`.

## 9. Golden file names **[lint]**

`screenMatchesGolden(name)` writes `goldens/<name>.png` next to the test:

```
[<subdir>/]<state>.<theme>[.landscape][.<modifier>…]
```

- Use `default` as the state when the test only has a single state.
- The `icons/` goldens are exempt from the theme segment.
- For compound states the theme goes last: `status.valid.soon.light`.
- Lowercase snake_case. Modifiers always follow the theme. Only these are allowed:
  - `landscape`, `focused`, `a11y`, `nl`, `tablet`, `scrolled`
  - a text scale factor such as `2x`, `3x` or `1_5x`. Name the factor, don't use `scaled`.
- The theme or orientation is never part of the state: `generic_retry.dark.landscape`, not
  `generic_retry_dark_landscape.dark`.
- To add a new modifier, add it to this list and to `_goldenModifiers` in `tool/lint_tests.dart`,
  otherwise the lint rejects it.
- Pass the name as a string literal, and delete goldens no test uses anymore: the lint reports every PNG under
  `goldens/` (outside `failures/`) that no `screenMatchesGolden` call references.

## Templates

### Bloc test

```dart
void main() {
  late MockLanguageRepository languageRepository;

  setUp(() {
    languageRepository = MockLanguageRepository();
  });

  blocTest(
    'should emit Success when locales load',
    setUp: () {
      when(languageRepository.getAvailableLocales()).thenAnswer((_) async => [const Locale('en')]);
    },
    build: () => ChangeLanguageBloc(languageRepository),
    act: (bloc) => bloc.add(ChangeLanguageLoadTriggered()),
    expect: () => [isA<ChangeLanguageSuccess>()],
  );
}
```

### Usecase / repository test

```dart
void main() {
  late MockStore store;
  late RevocationRepositoryImpl repository;

  setUp(() {
    store = MockStore();
    repository = RevocationRepositoryImpl(store);
  });

  group('getRevocationCodeSaved', () {
    test('should return the stored flag', () async {
      when(store.getRevocationCodeSavedFlag()).thenAnswer((_) async => true);

      final result = await repository.getRevocationCodeSaved();

      expect(result, true);
    });
  });
}
```

### Screen test

```dart
void main() {
  group('widgets', () {
    testWidgets('should render a MenuItem for every category', (tester) async {
      await _pumpOverview(tester, _loadedState);

      expect(find.byType(MenuItem), findsNWidgets(3));
    });
  });

  group('goldens', () {
    testGoldens('HelpOverviewScreen light', (tester) async {
      await _pumpOverview(tester, _loadedState);

      await screenMatchesGolden('overview.light');
    });

    testGoldens('HelpOverviewScreen dark', (tester) async {
      await _pumpOverview(tester, _loadedState, brightness: Brightness.dark);

      await screenMatchesGolden('overview.dark');
    });
  });
}
```
