import 'package:flutter/scheduler.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:material_ui/material_ui.dart';

import '../../common/widget/utility/pin_validation_status_provider.dart';
import '../bloc/pin_bloc.dart';

/// Reports whether the nearest [PinBloc] is validating a PIN to the nearest [PinValidationStatus], if any.
/// Assumes the [PinBloc] and [PinValidationStatus] instances don't change while mounted.
class PinValidationStatusReporter extends StatefulWidget {
  final Widget child;

  const PinValidationStatusReporter({required this.child, super.key});

  @override
  State<PinValidationStatusReporter> createState() => _PinValidationStatusReporterState();
}

class _PinValidationStatusReporterState extends State<PinValidationStatusReporter> {
  PinValidationStatus? _pinValidationStatus;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _pinValidationStatus = context.read<PinValidationStatus?>();
  }

  @override
  Widget build(BuildContext context) {
    return BlocListener<PinBloc, PinState>(
      listener: (context, state) => _pinValidationStatus?.update(this, inProgress: state is PinValidateInProgress),
      child: widget.child,
    );
  }

  @override
  void dispose() {
    final pinValidationStatus = _pinValidationStatus;
    SchedulerBinding.instance.addPostFrameCallback((_) => pinValidationStatus?.update(this, inProgress: false));
    super.dispose();
  }
}
