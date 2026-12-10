import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/qr/edi_qr_code.dart';

void main() {
  test('should return issuance type for json with issue type', () {
    final Map<String, dynamic> input = {'id': '', 'type': 'issue'};
    expect(EdiQrCode.fromJson(input).type, EdiQrType.issuance);
  });

  test('should return disclosure type for json with verify type', () {
    final Map<String, dynamic> input = {'id': '', 'type': 'verify'};
    expect(EdiQrCode.fromJson(input).type, EdiQrType.disclosure);
  });

  test('should return sign type for json with sign type', () {
    final Map<String, dynamic> input = {'id': '', 'type': 'sign'};
    expect(EdiQrCode.fromJson(input).type, EdiQrType.sign);
  });
}
