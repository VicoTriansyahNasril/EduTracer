import 'package:flutter/material.dart';

/// Widest content column; tablets and landscape phones center it.
const double kMaxContentWidth = 720;

/// Body wrapper for M3+ screens: keeps content out of notches, the home
/// indicator and system bars, and caps its width on tablets.
class ResponsiveBody extends StatelessWidget {
  const ResponsiveBody({
    super.key,
    required this.child,
    this.maxWidth = kMaxContentWidth,
    this.bottom = true,
  });

  final Widget child;
  final double maxWidth;

  /// False when a bottom bar already handles the bottom inset.
  final bool bottom;

  @override
  Widget build(BuildContext context) => SafeArea(
    bottom: bottom,
    child: Align(
      alignment: Alignment.topCenter,
      child: ConstrainedBox(
        constraints: BoxConstraints(maxWidth: maxWidth),
        child: child,
      ),
    ),
  );
}

/// Centers [child] within [kMaxContentWidth] (for bottom bars).
class MaxWidth extends StatelessWidget {
  const MaxWidth({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => Center(
    heightFactor: 1,
    child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: kMaxContentWidth),
      child: child,
    ),
  );
}

/// Width from which [AdaptiveGrid] shows two columns.
const double kTwoColumnWidth = 700;

/// Widest content column of two-column screens.
const double kWideContentWidth = 1040;

/// Lays [children] out in one column on phones and two columns from
/// [kTwoColumnWidth]; children keep their natural height. Use inside a
/// scroll view.
class AdaptiveGrid extends StatelessWidget {
  const AdaptiveGrid({super.key, required this.children, this.spacing = 12});

  final List<Widget> children;
  final double spacing;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, constraints) {
      final twoColumns = constraints.maxWidth >= kTwoColumnWidth;
      final width = twoColumns
          ? (constraints.maxWidth - spacing) / 2
          : constraints.maxWidth;
      return Wrap(
        spacing: spacing,
        runSpacing: spacing,
        children: [for (final c in children) SizedBox(width: width, child: c)],
      );
    },
  );
}
