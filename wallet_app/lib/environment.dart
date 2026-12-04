import 'dart:io';

import 'package:flutter/foundation.dart';

/// A utility class for accessing environment-specific configurations.
///
/// This class provides static getters to retrieve values defined at compile-time.
class Environment {
  Environment._();

  /// Indicates whether mock repositories should be used. Defaults to false.
  ///
  /// Set using: `flutter build --dart-define=MOCK_REPOSITORIES=true`
  static bool get mockRepositories => const bool.fromEnvironment('MOCK_REPOSITORIES', defaultValue: false);

  /// Indicates whether debug options are enabled, e.g. to display the notifications debug screen.
  ///
  /// Set using: `flutter build --dart-define=SHOW_DEBUG_OPTIONS=true`
  static bool get showDebugOptions => const bool.fromEnvironment('SHOW_DEBUG_OPTIONS', defaultValue: false);

  /// Indicates whether technical error details (error type, description and data) are shown in the error details
  /// sheet. Defaults to false, in which case only the error type is shown.
  ///
  /// Set using: `flutter build --dart-define=SHOW_ERROR_DETAILS=true`
  static bool get showErrorDetails => const bool.fromEnvironment('SHOW_ERROR_DETAILS', defaultValue: false);

  /// Includes the temporary Close Proximity WRPRC strict mode switch. Defaults to false.
  ///
  /// Without this flag, Close Proximity always requires a WRPRC, including when a previous build saved otherwise.
  /// Set using: `flutter build --dart-define=ENABLE_WRPRC_STRICT_MODE_TOGGLE=true`
  static bool get enableWrprcStrictModeToggle =>
      const bool.fromEnvironment('ENABLE_WRPRC_STRICT_MODE_TOGGLE', defaultValue: false);

  /// Includes the menu item that shares a link to the public demo page of the app, meant for the Pub build only.
  ///
  /// Set using: `flutter build --dart-define=SHOW_SHARE_APP=true`
  static bool get showShareApp => const bool.fromEnvironment('SHOW_SHARE_APP', defaultValue: false);

  /// Indicates whether the application is currently running in a test environment.
  static bool get isTest => Platform.environment.containsKey('FLUTTER_TEST');

  /// Indicates whether the auto-lock feature should be disabled. Defaults to false.
  ///
  /// Auto-lock can only be disabled when the app is not running in release mode.
  /// Set using: `flutter build --dart-define=DISABLE_AUTO_LOCK=true`
  static bool get disableAutoLock =>
      const bool.fromEnvironment('DISABLE_AUTO_LOCK', defaultValue: false) && !kReleaseMode;

  /// A convenience getter that returns `true` if either `mockRepositories` or `isTest` is `true`.
  static bool get isMockOrTest => mockRepositories || isTest;

  /// The URL for the demo relying party.
  ///
  /// Set using: `flutter build --dart-define=DEMO_INDEX_URL=https://example.org/demo`
  static String get demoIndexUrl => const String.fromEnvironment('DEMO_INDEX_URL');

  /// The numeric App Store id of the app, used to link to its App Store page (iOS only).
  ///
  /// Set using: `flutter build --dart-define=APP_STORE_ID=1234567890`
  /// The Fastlane build lanes fail when this is not provided.
  static String get appStoreId => const String.fromEnvironment('APP_STORE_ID');

  /// The DSN for Sentry error reporting.
  ///
  /// Set using: `flutter build --dart-define=SENTRY_DSN=your_sentry_dsn`
  static String get sentryDsn => const String.fromEnvironment('SENTRY_DSN');

  /// Indicates whether a Sentry DSN has been provided.
  static bool get hasSentryDsn => sentryDsn.isNotEmpty;

  /// Indicates whether release/profile builds may emit device logs and Sentry Logs.
  ///
  /// Defaults to false; release/profile builds must opt in explicitly.
  /// Set using: `flutter build --dart-define=ALLOW_RELEASE_LOGS=true`
  static bool get allowReleaseLogs => const bool.fromEnvironment('ALLOW_RELEASE_LOGS', defaultValue: false);

  /// Indicates whether device logs and Sentry Logs are enabled for this build.
  static bool get allowLogs => kDebugMode || allowReleaseLogs;

  /// The environment name for Sentry (e.g., "development", "production").
  ///
  /// Set using: `flutter build --dart-define=SENTRY_ENVIRONMENT=production`
  static String get sentryEnvironment =>
      const String.fromEnvironment('SENTRY_ENVIRONMENT', defaultValue: 'unspecified');

  /// The release version for Sentry.
  ///
  /// Returns null when unset.
  /// Set using: `flutter build --dart-define=SENTRY_RELEASE=1.0.0`
  static String? sentryRelease() {
    const release = String.fromEnvironment('SENTRY_RELEASE', defaultValue: 'unspecified');
    if (release == 'unspecified') {
      return null;
    } else {
      return release;
    }
  }
}
