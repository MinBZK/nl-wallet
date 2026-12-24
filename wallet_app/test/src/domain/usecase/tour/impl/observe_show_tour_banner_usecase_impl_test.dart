import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/data/repository/tour/tour_repository.dart';
import 'package:wallet/src/domain/usecase/tour/impl/observe_show_tour_banner_usecase_impl.dart';
import 'package:wallet/src/domain/usecase/tour/observe_show_tour_banner_usecase.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late TourRepository mockTourRepository;

  late ObserveShowTourBannerUseCase useCase;

  setUp(() {
    mockTourRepository = MockTourRepository();

    useCase = ObserveShowTourBannerUseCaseImpl(
      mockTourRepository,
    );
  });

  test('should return `showTourBanner` stream on invoke', () async {
    when(mockTourRepository.showTourBanner).thenAnswer(
      (_) => (() async* {
        yield true;
        await pumpEventQueue();
        yield false;
      })(),
    );

    await expectLater(useCase.invoke(), emitsInOrder([true, false]));
    verify(mockTourRepository.showTourBanner).called(1);
  });
}
