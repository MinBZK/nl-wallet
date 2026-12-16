import 'dart:typed_data';

import 'package:test/test.dart';
import 'package:wallet/src/domain/model/app_image_data.dart';
import 'package:wallet/src/domain/model/converter/app_image_data_converter.dart';

void main() {
  const AppImageDataConverter converter = AppImageDataConverter();

  test('should survive a json roundtrip for an asset image', () {
    const image = AppAssetImage('asset');
    final json = converter.toJson(image);
    final decodedImage = converter.fromJson(json);

    expect(image, equals(decodedImage));
  });

  test('should survive a json roundtrip for a memory image', () {
    final image = AppMemoryImage(Uint8List.fromList([0xca, 0xfe]));
    final json = converter.toJson(image);
    final decodedImage = converter.fromJson(json);

    expect(image, equals(decodedImage));
  });

  test('should survive a json roundtrip for an svg image', () {
    const image = SvgImage('SVG');
    final json = converter.toJson(image);
    final decodedImage = converter.fromJson(json);

    expect(image, equals(decodedImage));
  });

  test('should throw when decoding an unsupported type', () {
    expect(
      () => converter.fromJson({'type': 'non-existent-type'}),
      throwsA(isA<UnsupportedError>()),
    );
  });
}
