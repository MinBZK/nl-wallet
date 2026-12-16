import 'dart:async';
import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/data/service/semantics_event_service.dart';

void main() {
  late SemanticsEventService semanticsEventService;

  setUp(() {
    semanticsEventService = SemanticsEventService();
  });

  test('should emit an event on actionEventStream when notifying onSemanticsActionEvent', () async {
    final testEvent = const SemanticsActionEvent(viewId: 1, nodeId: 2, type: SemanticsAction.tap, arguments: 'test');
    final Completer<SemanticsActionEvent> completer = Completer();
    semanticsEventService.actionEventStream.listen(completer.complete);

    PlatformDispatcher.instance.onSemanticsActionEvent?.call(testEvent);

    final receivedEvent = await completer.future;

    expect(receivedEvent, equals(testEvent));
  });
}
