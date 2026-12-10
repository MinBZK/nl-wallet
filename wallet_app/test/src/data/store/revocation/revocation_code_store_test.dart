import 'package:flutter_test/flutter_test.dart';
import 'package:shared_preferences/shared_preferences.dart';
import 'package:wallet/src/data/store/impl/revocation_code_store_impl.dart';

void main() {
  late SharedPreferences sharedPreferences;
  late RevocationCodeStoreImpl store;

  setUp(() async {
    SharedPreferences.setMockInitialValues({});
    sharedPreferences = await SharedPreferences.getInstance();
    store = RevocationCodeStoreImpl(SharedPreferences.getInstance);
  });

  tearDown(SharedPreferences.resetStatic);

  test('should return the value from preferences on getRevocationCodeSavedFlag', () async {
    await sharedPreferences.setBool(kRevocationCodeSavedKey, true);

    final result = await store.getRevocationCodeSavedFlag();

    expect(result, true);
  });

  test('should return false if not present on getRevocationCodeSavedFlag', () async {
    final result = await store.getRevocationCodeSavedFlag();

    expect(result, false);
  });

  test('should set the value in preferences on setRevocationCodeSavedFlag', () async {
    await store.setRevocationCodeSavedFlag(saved: true);

    final result = sharedPreferences.getBool(kRevocationCodeSavedKey);

    expect(result, true);
  });
}
