import 'dart:developer';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:path/path.dart' as path;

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

  @override
  File getFailureFile(String failure, Uri golden, Uri basedir) {
    // Adjusted from LocalFileComparator.getFailureFile with added parent directory
    final fileName = golden.pathSegments.last;
    final testName = '${fileName.split(path.extension(fileName))[0]}_$failure.png';

    final parent = golden.pathSegments[golden.pathSegments.length - 2];
    var failurePath = path.join(path.fromUri(basedir), 'failures');
    if (parent != 'goldens') {
      failurePath = path.join(failurePath, parent);
    }
    failurePath = path.join(failurePath, testName);

    return File(failurePath);
  }
}
