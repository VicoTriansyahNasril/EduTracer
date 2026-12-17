import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';

/// A device to pump a screen on.
class TestDevice {
  const TestDevice(
    this.name,
    this.size, {
    this.textScale = 1.0,
    this.padding = EdgeInsets.zero,
  });

  final String name;
  final Size size;
  final double textScale;

  /// Simulated notch / home indicator / system bars.
  final EdgeInsets padding;
}

const devices = [
  TestDevice('small phone', Size(320, 568)),
  TestDevice(
    'notched phone',
    Size(390, 844),
    padding: EdgeInsets.only(top: 47, bottom: 34),
  ),
  TestDevice('tablet', Size(1024, 768)),
  TestDevice('large text', Size(360, 740), textScale: 2.0),
  TestDevice(
    'landscape phone',
    Size(844, 390),
    padding: EdgeInsets.only(left: 47, right: 47, bottom: 21),
  ),
];

/// Sets the surface size, safe-area padding and text scale of the test view
/// for [device] (reset after the test).
void useDevice(WidgetTester tester, TestDevice device) {
  tester.view.physicalSize = device.size;
  tester.view.devicePixelRatio = 1.0;
  tester.view.padding = FakeViewPadding(
    left: device.padding.left,
    top: device.padding.top,
    right: device.padding.right,
    bottom: device.padding.bottom,
  );
  tester.view.viewPadding = tester.view.padding;
  tester.platformDispatcher.textScaleFactorTestValue = device.textScale;
  addTearDown(tester.view.reset);
  addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
}

/// Fails if a layout overflow (or any other exception) was reported.
void expectNoOverflow(WidgetTester tester) {
  expect(tester.takeException(), isNull);
}

/// The bottom edge of [finder] is above the home indicator / nav bar.
void expectAboveHomeIndicator(
  WidgetTester tester,
  Finder finder,
  TestDevice device,
) {
  expect(
    tester.getRect(finder).bottom,
    lessThanOrEqualTo(device.size.height - device.padding.bottom),
    reason: '${device.name}: bottom action under the home indicator',
  );
}

/// [finder] lies inside the safe area (notch, home indicator, side insets).
void expectInsideSafeArea(
  WidgetTester tester,
  Finder finder,
  TestDevice device,
) {
  final r = tester.getRect(finder);
  final p = device.padding;
  final reason = '${device.name}: outside the safe area ($r)';
  expect(r.top, greaterThanOrEqualTo(p.top), reason: reason);
  expect(r.left, greaterThanOrEqualTo(p.left), reason: reason);
  expect(
    r.right,
    lessThanOrEqualTo(device.size.width - p.right),
    reason: reason,
  );
  expect(
    r.bottom,
    lessThanOrEqualTo(device.size.height - p.bottom),
    reason: reason,
  );
}

/// Simulates an open software keyboard of [height] logical pixels.
void withKeyboard(WidgetTester tester, {double height = 300}) {
  tester.view.viewInsets = FakeViewPadding(bottom: height);
  addTearDown(tester.view.resetViewInsets);
}
