import 'dart:async';
import 'dart:math';

import 'package:fimber/fimber.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_staggered_grid_view/flutter_staggered_grid_view.dart';
import 'package:material_ui/material_ui.dart';
import 'package:rxdart/rxdart.dart';
import 'package:visibility_detector/visibility_detector.dart';

import '../../data/service/announcement_service.dart';
import '../../data/service/event/app_event_coordinator.dart';
import '../../domain/model/card/wallet_card.dart';
import '../../domain/usecase/wallet/observe_wallet_locked_usecase.dart';
import '../../navigation/secured_page_route.dart';
import '../../navigation/wallet_routes.dart';
import '../../util/extension/build_context_extension.dart';
import '../../util/extension/string_extension.dart';
import '../../wallet_constants.dart';
import '../banner/banner_list.dart';
import '../card/detail/argument/card_detail_screen_argument.dart';
import '../card/detail/card_detail_screen.dart';
import '../common/sheet/qr_action_sheet.dart';
import '../common/widget/activity_summary.dart';
import '../common/widget/button/icon/help_icon_button.dart';
import '../common/widget/button/icon/menu_icon_text_button.dart';
import '../common/widget/button/icon/qr_icon_button.dart';
import '../common/widget/button/qr_action_button.dart';
import '../common/widget/card/wallet_card_item.dart';
import '../common/widget/centered_loading_indicator.dart';
import '../common/widget/fade_in_at_offset.dart';
import '../common/widget/text_with_link.dart';
import '../common/widget/utility/focus_on_init.dart';
import '../common/widget/wallet_app_bar.dart';
import '../common/widget/wallet_scrollbar.dart';
import 'argument/dashboard_screen_argument.dart';
import 'bloc/dashboard_bloc.dart';

const _kMaxCrossAxisCount = 2;

class DashboardScreen extends StatefulWidget {
  static DashboardScreenArgument? getArgument(RouteSettings settings) {
    final args = settings.arguments;
    if (args == null) return null;
    try {
      return DashboardScreenArgument.fromJson(args as Map<String, dynamic>);
    } catch (exception, stacktrace) {
      Fimber.e('Failed to decode $args', ex: exception, stacktrace: stacktrace);
      return null;
    }
  }

  const DashboardScreen({super.key});

  @override
  State<DashboardScreen> createState() => _DashboardScreenState();

  /// Show the [DashboardScreen], placing it at the root of the navigation stack. When [cards] are provided
  /// the [DashboardBloc] is initialized with these cards, so that they are instantly
  /// available, e.g. useful when triggering Hero animations.
  static void show(BuildContext context, {List<WalletCard>? cards}) {
    if (cards != null) SecuredPageRoute.overridePendingAnimation(const Duration(milliseconds: 1200));
    Navigator.restorablePushNamedAndRemoveUntil(
      context,
      WalletRoutes.dashboardRoute,
      ModalRoute.withName(WalletRoutes.splashRoute),
      arguments: cards == null ? null : DashboardScreenArgument(cards: cards).toJson(),
    );
  }
}

class _DashboardScreenState extends State<DashboardScreen> {
  final PublishSubject<VisibilityInfo> _visibilitySubject = PublishSubject<VisibilityInfo>();
  late final AppEventCoordinator _appEventCoordinator;
  late StreamSubscription _visibilitySubscription;
  bool _reportedVisible = false;

  @override
  void initState() {
    super.initState();
    _appEventCoordinator = context.read<AppEventCoordinator>();
    _visibilitySubscription =
        Rx.combineLatest2<bool, VisibilityInfo, bool>(
          context.read<ObserveWalletLockedUseCase>().invoke(),
          _visibilitySubject.stream,
          (locked, visibilityInfo) => !locked && visibilityInfo.visibleFraction >= 1,
        ).distinct().listen((visible) {
          final context = this.context;
          if (!context.mounted) return;
          _reportedVisible = visible;
          if (visible) {
            _appEventCoordinator.onDashboardShown();
            context.read<AnnouncementService>().announce(context.l10n.dashboardScreenOverviewAnnouncement);
          } else {
            _appEventCoordinator.onDashboardHidden();
          }
        });
  }

  @override
  void dispose() {
    _visibilitySubscription.cancel();
    // The visibility stream is no longer observed, so it can't report the dashboard being removed. Only report
    // it when this instance was the one that reported visible: a replacing dashboard can already be visible.
    if (_reportedVisible) _appEventCoordinator.onDashboardHidden();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      key: const Key('dashboardScreen'),
      appBar: _buildAppBar(context),
      body: VisibilityDetector(
        key: const Key('dashboardVisibilityDetector'),
        onVisibilityChanged: _visibilitySubject.add,
        child: _buildBody(context),
      ),
    );
  }

  PreferredSizeWidget _buildAppBar(BuildContext context) {
    return WalletAppBar(
      automaticallyImplyLeading: false,
      leading: _buildLeadingMenuButton(context),
      fadeInTitleOnScroll: false,
      leadingWidth: double.infinity,
      toolbarHeight: _appBarHeight(context),
      actions: [
        const FadeInAtOffset(
          visibleOffset: 150,
          appearOffset: 100,
          child: QrIconButton(),
        ),
        HelpIconButton(
          onPressed: () => Navigator.restorablePushNamed(context, WalletRoutes.helpOverviewRoute),
        ),
      ],
    );
  }

  /// Unlike the icon buttons the default height is designed for, the menu label scales with the font size.
  double _appBarHeight(BuildContext context) {
    final labelStyle = context.textTheme.labelLarge!;
    final labelHeight = context.textScaler.scale(labelStyle.fontSize!) * labelStyle.height!;
    return max(kWalletAppBarHeight, labelHeight);
  }

  /// Builds the menu button, wrapped in [Align] and [Semantics] to make sure the
  /// correct info and FocusArea is provided for TalkBack/VoiceOver.
  Widget _buildLeadingMenuButton(BuildContext context) {
    return Align(
      alignment: Alignment.centerLeft,
      child: FocusOnInit(
        key: ValueKey(context.read<DashboardBloc>().state.runtimeType),
        child: MenuIconTextButton(
          onPressed: () => Navigator.pushNamed(context, WalletRoutes.menuRoute),
        ),
      ),
    );
  }

  Widget _buildBody(BuildContext context) {
    return SafeArea(
      bottom: false,
      top: false,
      child: BlocBuilder<DashboardBloc, DashboardState>(
        builder: (context, state) {
          return switch (state) {
            DashboardStateInitial() => _buildLoading(),
            DashboardLoadInProgress() => _buildLoading(),
            DashboardLoadSuccess() => _buildContent(context, state),
            DashboardLoadFailure() => _buildError(context),
          };
        },
      ),
    );
  }

  Widget _buildLoading() {
    return const CenteredLoadingIndicator();
  }

  Widget _buildContent(BuildContext context, DashboardLoadSuccess state) {
    return WalletScrollbar(
      child: ListView(
        children: [
          const BannerList(),
          const SizedBox(height: 16),
          Center(
            child: QrActionButton(
              onPressed: () => QrActionSheet.show(context),
            ),
          ),
          const SizedBox(height: 16),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 16),
            child: ActivitySummary(
              events: state.history ?? [],
              onTap: () => Navigator.pushNamed(context, WalletRoutes.walletHistoryRoute),
            ),
          ),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 16),
            child: _buildCardsGrid(context, state.cards),
          ),
          _buildFooter(context),
          SizedBox(
            height: context.mediaQuery.padding.bottom,
          ),
        ],
      ),
    );
  }

  Widget _buildCardsGrid(BuildContext context, List<WalletCard> cards) {
    if (cards.isEmpty) return const SizedBox.shrink();

    final crossAxisCount = max(1, (context.mediaQuery.size.width / kCardBreakPointWidth).floor());
    final actualCrossAxisCount = min(crossAxisCount, _kMaxCrossAxisCount);

    return MasonryGridView.count(
      crossAxisCount: actualCrossAxisCount,
      mainAxisSpacing: 16,
      crossAxisSpacing: 16,
      shrinkWrap: true,
      physics: const NeverScrollableScrollPhysics(),
      itemCount: cards.length,
      itemBuilder: (context, index) => _buildCardListItem(context, cards[index]),
    );
  }

  Widget _buildFooter(BuildContext context) {
    final cta = context.l10n.dashboardScreenFooterCta;
    final fullString = context.l10n.dashboardScreenFooter(cta);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 40, horizontal: 24),
      child: TextWithLink(
        linkText: cta,
        fullText: fullString,
        textAlign: TextAlign.center,
        onLinkPressed: () => Navigator.pushNamed(context, WalletRoutes.aboutRoute),
        style: context.textTheme.bodyMedium,
      ),
    );
  }

  Widget _buildCardListItem(BuildContext context, WalletCard walletCard) {
    return Hero(
      tag: walletCard.hashCode,
      child: WalletCardItem.fromWalletCard(
        context,
        walletCard,
        key: Key(walletCard.attestationType),
        onPressed: () => _onCardPressed(context, walletCard),
      ),
    );
  }

  void _onCardPressed(BuildContext context, WalletCard walletCard) {
    SecuredPageRoute.overridePendingAnimation(kPreferredCardDetailEntryTransitionDuration);
    Navigator.restorablePushNamed(
      context,
      WalletRoutes.cardDetailRoute,
      arguments: CardDetailScreenArgument.fromCard(walletCard).toJson(),
    );
  }

  Widget _buildError(BuildContext context) {
    return SafeArea(
      minimum: const EdgeInsets.only(left: 16, right: 16, bottom: 16),
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          const Spacer(),
          Text(
            context.l10n.errorScreenGenericDescription,
            textAlign: TextAlign.center,
          ),
          const Spacer(),
          ElevatedButton(
            onPressed: () => context.read<DashboardBloc>().add(const DashboardLoadTriggered()),
            child: Text.rich(context.l10n.generalRetry.toTextSpan(context)),
          ),
        ],
      ),
    );
  }
}
