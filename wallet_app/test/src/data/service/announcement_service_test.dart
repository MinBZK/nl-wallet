import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/l10n/generated/app_localizations.dart';
import 'package:wallet/src/data/service/announcement_service.dart';

import '../../test_util/test_utils.dart';

void main() {
  late AppLocalizations l10n;

  setUp(() async {
    l10n = await TestUtils.englishLocalizations;
  });

  testWidgets('should not throw on announceEnteredDigits', (tester) async {
    await tester.pumpWidget(
      MediaQuery(
        data: const MediaQueryData(accessibleNavigation: true),
        child: Builder(
          builder: (BuildContext context) {
            final service = AnnouncementService(context);
            service.announceEnteredDigits(l10n, 2);
            return const Placeholder();
          },
        ),
      ),
    );
  });

  testWidgets('should not throw on announce', (tester) async {
    await tester.pumpWidget(
      MediaQuery(
        data: const MediaQueryData(accessibleNavigation: true),
        child: Builder(
          builder: (BuildContext context) {
            final service = AnnouncementService(context);
            service.announce('test_announcement');
            return const Placeholder();
          },
        ),
      ),
    );
  });

  testWidgets('should have announcementsEnabled true (fetched through MediaQuery)', (tester) async {
    await tester.pumpWidget(
      MediaQuery(
        data: const MediaQueryData(accessibleNavigation: true),
        child: Builder(
          builder: (BuildContext context) {
            final service = AnnouncementService(context);
            expect(service.announcementsEnabled, isTrue);
            return const Placeholder();
          },
        ),
      ),
    );
  });

  testWidgets('should have announcementsEnabled false (fetched through MediaQuery)', (tester) async {
    await tester.pumpWidget(
      MediaQuery(
        data: const MediaQueryData(accessibleNavigation: false),
        child: Builder(
          builder: (BuildContext context) {
            final service = AnnouncementService(context);
            expect(service.announcementsEnabled, isFalse);
            return const Placeholder();
          },
        ),
      ),
    );
  });
}
