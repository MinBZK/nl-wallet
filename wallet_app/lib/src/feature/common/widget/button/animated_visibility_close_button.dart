import 'package:material_ui/material_ui.dart';

import '../../../../wallet_constants.dart';
import 'icon/close_icon_button.dart';

class AnimatedVisibilityCloseButton extends StatelessWidget {
  final VoidCallback? onPressed;
  final bool visible;

  const AnimatedVisibilityCloseButton({
    required this.visible,
    this.onPressed,
    super.key,
  });

  @override
  Widget build(BuildContext context) {
    return AnimatedOpacity(
      opacity: visible ? 1 : 0,
      duration: kDefaultAnimationDuration,
      child: IgnorePointer(
        ignoring: !visible,
        child: CloseIconButton(
          onPressed: onPressed,
        ),
      ),
    );
  }
}
