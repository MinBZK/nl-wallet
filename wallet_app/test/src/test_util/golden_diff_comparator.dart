import 'dart:developer';

import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';

class GoldenDiffComparator extends LocalFileComparator {
  final Uri testDir;
  final double tolerance;

  GoldenDiffComparator(
    this.testDir, {
    this.tolerance = 0.00025 /* 0.025% */,
  }) : super(testDir);

  @override
  Future<void> update(Uri golden, Uint8List imageBytes) => super.update(testDir.resolveUri(golden), imageBytes);

  @override
  Future<bool> compare(Uint8List imageBytes, Uri golden) async {
    final goldenPath = testDir.resolveUri(golden);
    final ComparisonResult result = await GoldenFileComparator.compareLists(
      imageBytes,
      await getGoldenBytes(goldenPath),
    );

    // Everything looks great!
    if (result.passed) return true;

    // Test didn't pass, check if it's within our tolerance levels
    if (result.diffPercent <= tolerance) {
      log('A tolerable difference of ${result.diffPercent * 100}% was found when comparing $goldenPath.');
      return true;
    }

    // Test didn't pass and doesn't fall within the provided tolerance level, fail test.
    final String error = await generateFailureOutput(result, golden, testDir);
    throw FlutterError(error);
  }
}
