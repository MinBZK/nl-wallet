import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/app_image_data.dart';
import 'package:wallet/src/feature/common/widget/organization/organization_logo.dart';
import 'package:wallet/src/wallet_assets.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../test_util/golden_utils.dart';

void main() {
  const kGoldenSize = Size(80, 80);

  group('goldens', () {
    testGoldens(
      'rijks logo light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          OrganizationLogo(
            image: const AppAssetImage(WalletAssets.logo_rijksoverheid),
            size: kGoldenSize.height,
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('organization_logo/rijks.light');
      },
    );

    testGoldens(
      'logo light - landscape',
      (tester) async {
        const landscapeSvg = '''
          <svg width="400px" height="100px" viewBox="0 0 400 100" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">
            <title>traffic</title>
            <g id="traffic" stroke="none" stroke-width="1" fill="none" fill-rule="evenodd">
              <circle id="Oval" fill="#FF991C" cx="200" cy="50" r="33"></circle>
              <circle id="Oval" fill="#35AD24" cx="80" cy="50" r="33"></circle>
              <circle id="Oval" fill="#FF0000" cx="320" cy="50" r="33"></circle>
            </g>
          </svg>
        ''';
        await tester.pumpWidgetWithAppWrapper(
          OrganizationLogo(
            image: const SvgImage(landscapeSvg),
            size: kGoldenSize.height,
          ),
          surfaceSize: kGoldenSize,
        );

        await screenMatchesGolden('organization_logo/default.light.landscape');
      },
    );

    testGoldens(
      'portrait logo light',
      (tester) async {
        final amsterdamPortraitSvg = '''
          <svg id="Amsterdam" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 186.3 633.7" width="735" height="2500">
            <style>.st0{fill:red}</style>
            <path class="st0" d="M0 596.5l55.9-55.9L0 484.7l37.3-37.3 55.9 55.9 55.9-55.9 37.3 37.3-55.9 55.9 55.9 55.9-37.4 37.2-55.9-55.9-55.9 55.9L0 596.5zM0 149l55.9-55.9L0 37.3 37.3 0l55.9 55.9L149 0l37.3 37.3-55.9 55.9 55.9 55.9-37.3 37.2-55.9-55.9-55.9 55.9L0 149zM0 372.9L55.9 317 0 261.2l37.3-37.3 55.9 55.9 55.9-55.9 37.3 37.3-55.9 55.9 55.9 55.9-37.4 37.2-55.9-55.9-55.9 55.9L0 372.9z"/>
          </svg>''';
        await tester.pumpWidgetWithAppWrapper(
          OrganizationLogo(
            image: SvgImage(amsterdamPortraitSvg),
            size: kGoldenSize.height,
          ),
          surfaceSize: kGoldenSize,
        );

        await screenMatchesGolden('organization_logo/portrait.light');
      },
    );
  });

  group('widgets', () {
    testWidgets('should show the image', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        OrganizationLogo(
          image: const AppAssetImage(WalletAssets.logo_rijksoverheid),
          size: kGoldenSize.height,
        ),
      );

      // Validate that the widget exists
      final widgetFinder = find.image(const AssetImage(WalletAssets.logo_rijksoverheid));

      expect(widgetFinder, findsOneWidget);
    });
  });
}
