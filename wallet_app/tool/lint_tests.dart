// Lints the conventions described in `test/README.md`.
//
// Usage (from `wallet_app/`):
//   dart run tool/lint_tests.dart
//
// Prints every violation and exits with a non-zero status if there are any.
import 'dart:io';

import 'package:analyzer/dart/analysis/utilities.dart';
import 'package:analyzer/dart/ast/ast.dart';
import 'package:analyzer/dart/ast/token.dart';
import 'package:analyzer/dart/ast/visitor.dart';
import 'package:analyzer/source/line_info.dart';

const _testDir = 'test/src';

/// LTC IDs (`ltc12`) may lead a test name; they link tests to use cases (see wallet_docs/_ext/ltc_linker.py).
const _ltcPrefix = r'(?:ltc\d+ )*';

/// Section markers such as `// Arrange` or `// Act: invoke it`; layout is shown with blank lines instead.
final _sectionComment = RegExp(
  r'^//\s*(Arrange|Act|Assert|Given|When|Then)\s*(:\s*\S.*|\(.*\))?\s*$',
);
final _testName = RegExp(
  '^$_ltcPrefix'
  'should ',
);
final _goldenTestName = RegExp(
  '^$_ltcPrefix'
  r'\S.* (light|dark)( - landscape)?$',
);
const _goldenModifiers = {'landscape', 'focused', 'a11y', 'nl', 'tablet', 'scrolled'};

/// A text scale factor modifier such as `2x` or `1_5x` (use these instead of `scaled`).
final _scaleModifier = RegExp(r'^\d+(_\d+)?x$');
final _themeInState = RegExp(r'(^|_)(light|dark|landscape)(_|$)');

/// The state comes first, then the theme, then modifiers; theme and orientation never live inside the state.
bool _hasValidGoldenOrder(String name) {
  final segments = name.split('/').last.split('.');
  final theme = segments.indexWhere((s) => s == 'light' || s == 'dark');
  if (theme < 1) return false;
  final state = segments.sublist(0, theme);
  if (segments.any((s) => s.contains('scaled'))) return false;
  if (!segments.skip(theme + 1).every((s) => _goldenModifiers.contains(s) || _scaleModifier.hasMatch(s))) return false;
  return !state.any((s) => _goldenModifiers.contains(s) || _scaleModifier.hasMatch(s) || _themeInState.hasMatch(s));
}

/// Text scaling is described by its factor (`2x`), not by words like `scaled`.
final _scaleWords = RegExp('scaled|text ?scal', caseSensitive: false);

final _goldenFileName = RegExp(r'^([a-z0-9_]+/)*([a-z0-9_]+\.)+(light|dark)(\.[a-z0-9_]+)*$');

class Violation {
  const Violation(this.file, this.line, this.rule, this.detail);

  final String file;
  final int line;
  final String rule;
  final String detail;

  @override
  String toString() => line > 0 ? '$file:$line  [$rule] $detail' : '$file  [$rule] $detail';
}

void main() {
  final files =
      Directory(_testDir)
          .listSync(recursive: true)
          .whereType<File>()
          .where((f) => f.path.endsWith('_test.dart'))
          .toList()
        ..sort((a, b) => a.path.compareTo(b.path));

  final referencedGoldens = <String>{};
  final violations = [
    ...files.expand((file) => lintFile(file, referencedGoldens)),
    ...orphanedGoldens(referencedGoldens),
  ];

  violations.forEach(stdout.writeln);
  stdout.writeln('${violations.length} violation(s) in ${files.length} test files.');
  if (violations.isNotEmpty) exit(1);
}

const _blocTestKeyOrder = [
  'setUp',
  'build',
  'seed',
  'act',
  'wait',
  'expect',
  'verify',
  'errors',
  'tearDown',
  'skip',
  'tags',
];

final _assertion = RegExp(
  r'(?:await\s+)?(expect|expectLater|verify|verifyNever|verifyInOrder|verifyZeroInteractions|'
  r'verifyNoMoreInteractions|screenMatchesGolden)\b',
);

/// Every golden PNG under [_testDir] that no `screenMatchesGolden` call references, so stale goldens get removed.
Iterable<Violation> orphanedGoldens(Set<String> referencedGoldens) {
  final goldens =
      Directory(_testDir)
          .listSync(recursive: true)
          .whereType<File>()
          .map((f) => f.path)
          .where((path) => path.endsWith('.png') && path.contains('/goldens/') && !path.contains('/failures/'))
          .toList()
        ..sort();
  return goldens
      .where((path) => !referencedGoldens.contains(path))
      .map((path) => Violation(path, 0, 'golden-orphan', 'not referenced by any screenMatchesGolden call'));
}

/// Lints [file] and adds the golden paths it references to [referencedGoldens].
Iterable<Violation> lintFile(File file, Set<String> referencedGoldens) {
  final source = file.readAsStringSync();
  final parsed = parseString(content: source, path: file.path, throwIfDiagnostics: false);
  final visitor = _TestVisitor(file, source, parsed.lineInfo, referencedGoldens);
  parsed.unit.accept(visitor);
  for (var token = parsed.unit.beginToken; ; token = token.next!) {
    for (Token? comment = token.precedingComments; comment != null; comment = comment.next) {
      if (_sectionComment.hasMatch(comment.lexeme) &&
          source.substring(source.lastIndexOf('\n', comment.offset) + 1, comment.offset).trim().isEmpty) {
        visitor.report(comment.offset, 'section-comment', comment.lexeme.trim());
      }
    }
    if (token.isEof) break;
  }
  return visitor.violations;
}

class _TestVisitor extends RecursiveAstVisitor<void> {
  _TestVisitor(this.file, this.source, this.lines, this.referencedGoldens);

  final File file;
  final String source;
  final LineInfo lines;
  final Set<String> referencedGoldens;
  final violations = <Violation>[];
  final goldenNames = <String>{};
  static const tests = {'test', 'testWidgets', 'testGoldens', 'blocTest'};

  void report(int offset, String rule, String detail) {
    violations.add(Violation(file.path, lines.getLocation(offset).lineNumber, rule, detail));
  }

  @override
  void visitFunctionDeclaration(FunctionDeclaration node) {
    if (node.functionExpression.body case BlockFunctionBody(:final block) when node.name.lexeme == 'main') {
      final calls = block.statements
          .whereType<ExpressionStatement>()
          .map((s) => s.expression)
          .whereType<MethodInvocation>()
          .where(
            (call) => call.target == null && (call.methodName.name == 'group' || tests.contains(call.methodName.name)),
          );
      if (calls.length == 1 && calls.first.methodName.name == 'group') {
        final name = calls.first.argumentList.arguments.firstOrNull;
        if (name is SimpleStringLiteral && name.value != 'widgets' && name.value != 'goldens') {
          report(calls.first.offset, 'wrapping-group', name.value);
        }
      }
    }
    super.visitFunctionDeclaration(node);
  }

  @override
  void visitMethodInvocation(MethodInvocation node) {
    final kind = node.methodName.name;
    final args = node.argumentList.arguments;
    final first = args.firstOrNull;
    if (tests.contains(kind)) {
      if (kind == 'testGoldens') {
        if (first case StringLiteral(stringValue: final name?)) {
          if (!goldenNames.add(name)) report(node.offset, 'unique-name', name);
          if (!_goldenTestName.hasMatch(name) || _scaleWords.hasMatch(name)) {
            report(node.offset, 'golden-test-name', name);
          }
        }
      } else if (first is StringLiteral) {
        final name =
            first.stringValue ??
            (first is StringInterpolation ? source.substring(first.contentsOffset, first.contentsEnd) : null);
        if (name != null && !_testName.hasMatch(name)) report(node.offset, 'test-name', name);
      }

      if (kind == 'blocTest') {
        var previous = -1;
        for (final arg in args.whereType<NamedArgument>()) {
          final rank = _blocTestKeyOrder.indexOf(arg.name.lexeme);
          if (rank < 0) continue;
          if (rank < previous) {
            report(node.offset, 'bloc-test-order', first is StringLiteral ? first.stringValue ?? kind : kind);
            break;
          }
          previous = rank;
        }
      } else if (args case [_, FunctionExpression(body: BlockFunctionBody(:final block)), ...]) {
        _checkAssertionSpacing(block);
      }
    } else if (first case FunctionExpression(:final parameters, body: BlockFunctionBody(:final block, keyword: null))
        when kind == 'setUp' && parameters?.parameters.isEmpty == true) {
      if (block.statements.isEmpty && block.rightBracket.precedingComments == null) {
        report(node.offset, 'empty-setup', 'setUp(() {})');
      }
    } else if (kind == 'screenMatchesGolden') {
      if (first case StringLiteral(stringValue: final name?)) {
        if (!name.startsWith('icons/') && !(_goldenFileName.hasMatch(name) && _hasValidGoldenOrder(name))) {
          report(node.offset, 'golden-file-name', name);
        }
        final path = '${file.parent.path}/goldens/$name.png';
        referencedGoldens.add(path);
        if (!File(path).existsSync()) report(node.offset, 'golden-missing', name);
      } else if (first != null) {
        // The orphan check can only resolve literal names.
        report(node.offset, 'golden-name-literal', first.toSource());
      }
    }
    super.visitMethodInvocation(node);
  }

  void _checkAssertionSpacing(Block block) {
    final statements = block.statements;
    final index = statements.indexWhere((s) => _assertion.matchAsPrefix(source, s.offset) != null);
    if (index < 2) return;
    var line = lines.getLocation(statements[index].offset).lineNumber - 1;
    while (line > 0) {
      final previous = source.substring(lines.getOffsetOfLine(line - 1), lines.getOffsetOfLine(line)).trim();
      if (previous.isEmpty) return;
      if (!previous.startsWith('//')) {
        report(lines.getOffsetOfLine(line), 'blank-before-assertion', 'add a blank line before the first assertion');
        return;
      }
      line--;
    }
  }
}
