import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/l10n/generated/app_localizations.dart';
import 'package:wallet/src/data/repository/configuration/configuration_repository.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/configuration/flutter_app_configuration.dart';
import 'package:wallet/src/domain/model/pid/pid_attestation.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/model/tour/tour_video.dart';
import 'package:wallet/src/domain/usecase/tour/impl/fetch_tour_videos_usecase_impl.dart';
import 'package:wallet/src/wallet_assets.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late ConfigurationRepository mockConfigurationRepository;
  late FetchTourVideosUseCaseImpl useCase;

  const testBaseUrl = 'https://example.com/';
  final appConfig = const FlutterAppConfiguration(
    idleLockTimeout: Duration.zero,
    idleWarningTimeout: Duration.zero,
    backgroundLockTimeout: Duration.zero,
    staticAssetsBaseUrl: testBaseUrl,
    pidAttestations: [PidAttestation(attestationType: 'com.example.attestationType', format: .sdJwt)],
    maintenanceWindow: null,
    version: '0',
    environment: 'test',
  );

  setUp(() {
    mockConfigurationRepository = MockConfigurationRepository();
    useCase = FetchTourVideosUseCaseImpl(mockConfigurationRepository);

    when(mockConfigurationRepository.observeAppConfiguration).thenAnswer((_) => Stream.value(appConfig));
  });

  test('should return success with a list of tour videos matching the amount of video_slugs', () async {
    final result = await useCase.invoke();

    expect(result, isA<Success<List<TourVideo>>>());
    final videos = result.value!;
    expect(videos.length, WalletAssets.video_slugs.length);
  });

  test('should construct correct URLs for videos, thumbnails, and subtitles', () async {
    final result = await useCase.invoke();
    final videos = result.value!;

    for (var i = 0; i < videos.length; i++) {
      final video = videos[i];
      final slug = WalletAssets.video_slugs[i];

      // Check video URLs
      final expectedVideoUrlEn =
          '$testBaseUrl${WalletAssets.video_tour_video_url_placeholder.replaceAll(WalletAssets.language_placeholder, 'en').replaceAll(WalletAssets.slug_placeholder, slug)}';
      final expectedVideoUrlNl =
          '$testBaseUrl${WalletAssets.video_tour_video_url_placeholder.replaceAll(WalletAssets.language_placeholder, 'nl').replaceAll(WalletAssets.slug_placeholder, slug)}';
      expect(video.videoUrl[const Locale('en')], expectedVideoUrlEn);
      expect(video.videoUrl[const Locale('nl')], expectedVideoUrlNl);

      // Check thumbnail URLs
      final expectedThumbUrlEn = WalletAssets.video_tour_thumbnail_asset_placeholder
          .replaceAll(WalletAssets.language_placeholder, 'en')
          .replaceAll(WalletAssets.slug_placeholder, slug);
      final expectedThumbUrlNl = WalletAssets.video_tour_thumbnail_asset_placeholder
          .replaceAll(WalletAssets.language_placeholder, 'nl')
          .replaceAll(WalletAssets.slug_placeholder, slug);
      expect(video.videoThumb[const Locale('en')], expectedThumbUrlEn);
      expect(video.videoThumb[const Locale('nl')], expectedThumbUrlNl);

      // Check subtitle URLs
      final expectedSubtitleUrlEn =
          '$testBaseUrl${WalletAssets.video_tour_subtitle_url_placeholder.replaceAll(WalletAssets.language_placeholder, 'en').replaceAll(WalletAssets.slug_placeholder, slug)}';
      final expectedSubtitleUrlNl =
          '$testBaseUrl${WalletAssets.video_tour_subtitle_url_placeholder.replaceAll(WalletAssets.language_placeholder, 'nl').replaceAll(WalletAssets.slug_placeholder, slug)}';
      expect(video.subtitleUrl[const Locale('en')], expectedSubtitleUrlEn);
      expect(video.subtitleUrl[const Locale('nl')], expectedSubtitleUrlNl);
    }
  });

  test('should provide localized titles and bullet points for all supported locales', () async {
    final result = await useCase.invoke();
    final videos = result.value!;

    for (final video in videos) {
      for (final locale in AppLocalizations.supportedLocales) {
        expect(video.title[locale], isNotNull);
        expect(video.title[locale], isNotEmpty);
        expect(video.bulletPoints[locale], isNotNull);
        expect(video.bulletPoints[locale], isNotEmpty);
      }
    }
  });

  test('should create a correct map for supported video locales with createLocalizedAsset', () {
    final result = useCase.createLocalizedAsset((locale) => 'test_url_${locale.languageCode}');

    expect(result.length, WalletAssets.supported_video_language_codes.length);
    for (final langCode in WalletAssets.supported_video_language_codes) {
      final locale = Locale(langCode);
      expect(result[locale], 'test_url_$langCode');
    }
  });

  test('should create a correct map for supported l10n locales with createLocalizedText', () {
    final result = useCase.createLocalizedText((l10n) => l10n.videoTitle_intro);

    expect(result.length, AppLocalizations.supportedLocales.length);
    for (final locale in AppLocalizations.supportedLocales) {
      final localizations = lookupAppLocalizations(locale);
      expect(result[locale], localizations.videoTitle_intro);
    }
  });
}
