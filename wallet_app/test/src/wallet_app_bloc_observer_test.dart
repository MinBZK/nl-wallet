import 'package:fimber/fimber.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/wallet_app_bloc_observer.dart';

void main() {
  test('should log only the bloc and state types when the state changes', () {
    final tree = _RecordingTree();
    Fimber.plantTree(tree);
    addTearDown(() => Fimber.unplantTree(tree));
    final cubit = _TestCubit();
    addTearDown(cubit.close);

    WalletAppBlocObserver().onChange(cubit, const Change<Object>(currentState: 'private name', nextState: 123456));

    expect(tree.messages, ['> _TestCubit: String -> int']);
  });
}

class _TestCubit extends Cubit<Object> {
  _TestCubit() : super('private name');
}

class _RecordingTree extends LogTree {
  final messages = <String>[];

  @override
  List<String> getLevels() => ['D'];

  @override
  void log(String level, String message, {String? tag, dynamic ex, StackTrace? stacktrace}) {
    messages.add(message);
  }
}
