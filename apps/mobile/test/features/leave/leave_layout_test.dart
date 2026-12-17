import 'package:edutracer/features/leave/data/leave_api.dart';
import 'package:edutracer/features/leave/data/leave_models.dart';
import 'package:edutracer/features/leave/presentation/leave_detail_page.dart';
import 'package:edutracer/features/leave/presentation/leave_form_page.dart';
import 'package:edutracer/features/leave/presentation/leave_requests_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import '../../support/layout.dart';
import 'leave_fixtures.dart';

class _MockApi extends Mock implements LeaveApi {}

/// Safe-area and responsive checks of the leave request screens.
void main() {
  late _MockApi api;

  setUp(() => api = _MockApi());

  Future<void> pump(WidgetTester tester, Widget page) async {
    await tester.pumpWidget(
      RepositoryProvider<LeaveApi>.value(
        value: api,
        child: MaterialApp(home: page),
      ),
    );
    await tester.pumpAndSettle();
  }

  const longName = 'Siswa Dengan Nama Yang Sangat Panjang Sekali Sampai Dua';

  for (final device in devices) {
    testWidgets('leave list fits a ${device.name}', (tester) async {
      useDevice(tester, device);
      when(() => api.list(status: any(named: 'status'))).thenAnswer(
        (_) async => LeaveRequestPage([
          for (var i = 0; i < 12; i++)
            LeaveRequest.fromJson(
              leaveJson(id: 'l$i', studentName: '$longName $i'),
            ),
        ], null),
      );
      await pump(tester, const LeaveRequestsPage(canSubmit: true));
      expectNoOverflow(tester);
      final fab = find.byKey(const Key('new-leave'));
      expectAboveHomeIndicator(tester, fab, device);
      expectInsideSafeArea(tester, fab, device);
      expectInsideSafeArea(tester, find.text('Semua'), device);
      final last = find.text('$longName 11 · X-1');
      await tester.scrollUntilVisible(
        last,
        200,
        scrollable: find.byType(Scrollable).last,
      );
      await tester.pumpAndSettle();
      expectInsideSafeArea(tester, last, device);
    });

    testWidgets('leave form fits a ${device.name} with the keyboard', (
      tester,
    ) async {
      useDevice(tester, device);
      await pump(tester, LeaveFormPage(today: DateTime(2026, 12, 17)));
      expectNoOverflow(tester);
      final submit = find.byKey(const Key('submit-leave'));
      expectAboveHomeIndicator(tester, submit, device);
      expectInsideSafeArea(tester, submit, device);

      final reason = find.byKey(const Key('leave-reason'));
      await tester.scrollUntilVisible(
        reason,
        100,
        scrollable: find.byType(Scrollable).first,
      );
      withKeyboard(tester, height: device.size.height * 0.4);
      await tester.showKeyboard(reason);
      await tester.pumpAndSettle();
      expectNoOverflow(tester);
      await tester.ensureVisible(reason);
      await tester.pumpAndSettle();
      expect(
        tester.getRect(reason).top,
        lessThan(device.size.height * 0.6),
        reason: 'field above the keyboard',
      );
    });

    testWidgets('leave detail fits a ${device.name}', (tester) async {
      useDevice(tester, device);
      when(() => api.detail('l1')).thenAnswer(
        (_) async => LeaveRequestDetail.fromJson(
          leaveDetailJson(
            request: leaveJson(
              canReview: true,
              studentName: longName,
              reason: 'Alasan panjang. ' * 30,
            ),
            files: 5,
          ),
        ),
      );
      await pump(tester, const LeaveDetailPage(id: 'l1'));
      expectNoOverflow(tester);
      for (final key in ['approve-leave', 'reject-leave']) {
        final button = find.byKey(Key(key));
        expectAboveHomeIndicator(tester, button, device);
        expectInsideSafeArea(tester, button, device);
      }
      final last = find.text('Surat dokter 4.pdf');
      await tester.scrollUntilVisible(
        last,
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pumpAndSettle();
      expectInsideSafeArea(tester, last, device);
      expect(
        tester.getRect(last).bottom,
        lessThanOrEqualTo(
          tester.getRect(find.byKey(const Key('approve-leave'))).top,
        ),
        reason: 'last file not hidden by the action bar',
      );
    });
  }
}
