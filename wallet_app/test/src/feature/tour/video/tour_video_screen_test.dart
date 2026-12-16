import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mockito/mockito.dart';
import 'package:video_player/video_player.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/feature/error/error_screen.dart';
import 'package:wallet/src/feature/tour/video/tour_video_screen.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mocks.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

void main() {
  late MockVideoPlayerController mockVideoController;
  late MockInternetConnectionChecker mockInternetChecker;

  setUp(() {
    mockVideoController = MockVideoPlayerController();
    mockInternetChecker = MockInternetConnectionChecker();

    // Setup default mock behaviors
    when(mockVideoController.value).thenReturn(
      const VideoPlayerValue(
        isInitialized: true,
        size: Size(1920, 1080),
        duration: Duration(minutes: 5),
      ),
    );
    when(mockVideoController.initialize()).thenAnswer((_) => Future.value());
    when(mockVideoController.dispose()).thenAnswer((_) => Future.value());
  });

  group('widgets', () {
    testWidgets('should create widget successfully', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const TourVideoScreen(
          videoTitle: 'Video Title',
          videoUrl: 'https://example.com/video.mp4',
          subtitleUrl: 'https://example.com/subtitles.srt',
        ),
      );

      // Widget should be created successfully
      expect(find.byType(TourVideoScreen), findsOneWidget);
      expect(find.byType(Scaffold), findsAtLeastNWidgets(1));
    });

    testWidgets('should set system UI mode to immersive on init', (tester) async {
      // Track system chrome calls
      final methodCalls = <MethodCall>[];
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (MethodCall methodCall) async {
          methodCalls.add(methodCall);
          return null;
        },
      );

      await tester.pumpWidgetWithAppWrapper(
        const TourVideoScreen(
          videoTitle: 'Video Title',
          videoUrl: 'https://example.com/video.mp4',
          subtitleUrl: 'https://example.com/subtitles.srt',
        ),
      );

      // Verify immersive mode was set
      expect(
        methodCalls,
        contains(
          isA<MethodCall>()
              .having((call) => call.method, 'method', 'SystemChrome.setEnabledSystemUIMode')
              .having((call) => call.arguments, 'arguments', contains('SystemUiMode.immersive')),
        ),
      );
    });

    testWidgets('should handle initialization failure gracefully', (tester) async {
      when(mockInternetChecker.hasConnection).thenAnswer((_) async => true);
      await tester.pumpWidgetWithAppWrapper(
        TourVideoScreen(
          videoTitle: 'Video Title',
          videoUrl: 'invalid-url',
          subtitleUrl: 'invalid-subtitle-url',
          internetConnectionChecker: mockInternetChecker,
        ),
      );

      // Wait for initialization to complete
      await tester.pumpAndSettle();

      final l10n = await TestUtils.englishLocalizations;

      // Should not crash and should show generic error UI
      expect(find.byType(ErrorScreen), findsOneWidget);
      expect(find.text(l10n.errorScreenGenericHeadline), findsOneWidget);
    });

    testWidgets('should handle initialization failure gracefully - no internet', (tester) async {
      when(mockInternetChecker.hasConnection).thenAnswer((_) async => false);
      await tester.pumpWidgetWithAppWrapper(
        TourVideoScreen(
          videoTitle: 'Video Title',
          videoUrl: 'invalid-url',
          subtitleUrl: 'invalid-subtitle-url',
          internetConnectionChecker: mockInternetChecker,
        ),
      );

      // Wait for initialization to complete
      await tester.pumpAndSettle();

      final l10n = await TestUtils.englishLocalizations;

      // Should not crash and should show no internet error UI
      expect(find.byType(ErrorScreen), findsOneWidget);
      expect(find.text(l10n.errorScreenNoInternetHeadline), findsOneWidget);
    });
  });

  group('goldens', () {
    testGoldens('ltc14 no internet error light', (tester) async {
      when(mockInternetChecker.hasConnection).thenAnswer((_) async => false);
      await tester.pumpWidgetWithAppWrapper(
        TourVideoScreen(
          videoTitle: 'Video Title',
          videoUrl: 'invalid-url',
          subtitleUrl: 'invalid-subtitle-url',
          internetConnectionChecker: mockInternetChecker,
        ),
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('error.no_internet.light');
    });
  });

  group('TourVideoScreenArgument', () {
    test('ltc14 should parse valid arguments correctly on getArgument', () {
      final routeSettings = const RouteSettings(
        arguments: {
          'videoTitle': 'video_title',
          'videoUrl': 'https://example.com/video.mp4',
          'subtitleUrl': 'https://example.com/subtitles.srt',
        },
      );

      final argument = TourVideoScreen.getArgument(routeSettings);

      expect(argument, isNotNull);
      expect(argument.videoTitle, equals('video_title'));
      expect(argument.videoUrl, equals('https://example.com/video.mp4'));
      expect(argument.subtitleUrl, equals('https://example.com/subtitles.srt'));
    });

    test('ltc14 should throw UnsupportedError on getArgument for invalid arguments', () {
      final routeSettings = const RouteSettings(arguments: 'invalid arguments');

      expect(
        () => TourVideoScreen.getArgument(routeSettings),
        throwsA(isA<UnsupportedError>()),
      );
    });

    test('ltc14 should throw UnsupportedError on getArgument for null arguments', () {
      final routeSettings = const RouteSettings(arguments: null);

      expect(
        () => TourVideoScreen.getArgument(routeSettings),
        throwsA(isA<UnsupportedError>()),
      );
    });
  });

  group('VideoPlayerInitState', () {
    test('ltc14 should equal behaves as expected', () {
      expect(const VideoPlayerInitializing(), equals(const VideoPlayerInitializing()));
      expect(const VideoPlayerOk(), equals(const VideoPlayerOk()));
      expect(
        const VideoPlayerError(GenericError('', sourceError: 'test')),
        equals(const VideoPlayerError(GenericError('', sourceError: 'test'))),
      );
      expect(
        const VideoPlayerError(GenericError('', sourceError: 'test')),
        isNot(equals(const VideoPlayerError(GenericError('alt', sourceError: 'test')))),
      );
    });
  });
}
