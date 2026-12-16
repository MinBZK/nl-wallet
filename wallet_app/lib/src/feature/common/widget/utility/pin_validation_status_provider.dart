import 'package:material_ui/material_ui.dart';
import 'package:provider/provider.dart';

/// Widget that provides [PinValidationStatus] to the widgets created by [builder], e.g. so that a screen can disable
/// back navigation while a PIN is being validated. Every [PinPage] below this widget reports its status automatically.
class PinValidationStatusProvider extends StatelessWidget {
  /// A builder (instead of a child) to make sure the provided [BuildContext] can be used to look up
  /// [PinValidationStatus].
  final WidgetBuilder builder;

  const PinValidationStatusProvider({required this.builder, super.key});

  @override
  Widget build(BuildContext context) {
    return ChangeNotifierProvider<PinValidationStatus>(
      create: (context) => PinValidationStatus(),
      builder: (context, _) => builder(context),
    );
  }
}

/// Exposes whether an entered PIN is being validated.
///
/// While [isInProgress] is true, screens should ignore requests to go back or stop the flow.
/// Leaving the PIN page before validation completes could cause the flow to lose the result.
class PinValidationStatus extends ChangeNotifier {
  /// The reporter that is validating a PIN, if any. Kept so that a report from another reporter (e.g. the delayed
  /// report of a page that was just removed) can't reset the status reported by the active one.
  Object? _activeReporter;
  bool _disposed = false;

  bool get isInProgress => _activeReporter != null;

  /// Update the status of the provided [reporter].
  void update(Object reporter, {required bool inProgress}) {
    if (_disposed) return;
    final wasInProgress = isInProgress;
    if (inProgress) {
      _activeReporter = reporter;
    } else if (identical(_activeReporter, reporter)) {
      _activeReporter = null;
    }
    if (wasInProgress != isInProgress) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
