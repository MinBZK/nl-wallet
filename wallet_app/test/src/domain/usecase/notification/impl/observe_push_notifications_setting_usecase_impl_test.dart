import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/notification/notification_repository.dart';
import 'package:wallet/src/domain/usecase/notification/impl/observe_push_notifications_setting_usecase_impl.dart';
import 'package:wallet/src/domain/usecase/notification/observe_push_notifications_setting_usecase.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late NotificationRepository mockNotificationRepository;
  late ObservePushNotificationsSettingUseCase usecase;

  setUp(() {
    mockNotificationRepository = MockNotificationRepository();
    usecase = ObservePushNotificationsSettingUseCaseImpl(mockNotificationRepository);
  });

  test('should return the stream from notification repository', () async {
    when(mockNotificationRepository.observePushNotificationsEnabled()).thenAnswer(
      (_) => (() async* {
        yield true;
        await pumpEventQueue();
        yield false;
        await pumpEventQueue();
        yield true;
      })(),
    );

    await expectLater(usecase.invoke(), emitsInOrder([true, false, true]));
    verify(mockNotificationRepository.observePushNotificationsEnabled()).called(1);
    verifyNoMoreInteractions(mockNotificationRepository);
  });
}
