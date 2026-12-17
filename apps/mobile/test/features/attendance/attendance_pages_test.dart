import 'package:edutracer/features/attendance/data/attendance_api.dart';
import 'package:edutracer/features/attendance/data/attendance_models.dart';
import 'package:edutracer/features/attendance/presentation/my_attendance_page.dart';
import 'package:edutracer/features/attendance/presentation/open_session_sheet.dart';
import 'package:edutracer/features/attendance/presentation/scan_page.dart';
import 'package:edutracer/features/attendance/presentation/session_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import '../../support/layout.dart';
import 'attendance_fixtures.dart';

class _MockApi extends Mock implements AttendanceApi {}

void main() {
  late _MockApi api;

  setUpAll(() => registerFallbackValue(<String, AttendanceStatus>{}));
  setUp(() => api = _MockApi());

  Widget app(Widget home) => RepositoryProvider<AttendanceApi>.value(
    value: api,
    child: MaterialApp(home: home),
  );

  SessionDetail qrDetail() => SessionDetail.fromJson(
    detailJson(
      session: sessionJson(method: 'qr'),
      sariRecord: recordJson('sari', source: 'qr'),
    ),
  );

  void stubSession() {
    when(() => api.session('sesi-1')).thenAnswer((_) async => qrDetail());
    when(
      () => api.qrToken('sesi-1'),
    ).thenAnswer((_) async => const QrToken('token-1', Duration(seconds: 30)));
  }

  testWidgets('session page shows the roster, QR and saves a change', (
    tester,
  ) async {
    stubSession();
    when(() => api.saveRecords('sesi-1', any()))
        .thenAnswer((_) async => qrDetail());
    await tester.pumpWidget(app(const SessionPage(sessionId: 'sesi-1')));
    await tester.pump();
    await tester.pump();

    expect(find.text('Matematika · X-1'), findsOneWidget);
    expect(find.byKey(const Key('session-qr')), findsOneWidget);
    expect(find.text('Sari'), findsOneWidget);
    expect(find.text('Tersimpan'), findsOneWidget);

    final sick = find.widgetWithText(ChoiceChip, 'Sakit').last;
    await tester.ensureVisible(sick);
    await tester.pump();
    await tester.tap(sick);
    await tester.pump();
    expect(find.text('Simpan (1)'), findsOneWidget);
    await tester.tap(find.text('Simpan (1)'));
    await tester.pump();
    verify(() => api.saveRecords('sesi-1', {'tono': AttendanceStatus.sick}))
        .called(1);
  });

  testWidgets('closing asks for confirmation', (tester) async {
    stubSession();
    when(() => api.close('sesi-1')).thenAnswer(
      (_) async => SessionDetail.fromJson(
        detailJson(
          session: sessionJson(method: 'qr', status: 'closed'),
        ),
      ),
    );
    await tester.pumpWidget(app(const SessionPage(sessionId: 'sesi-1')));
    await tester.pump();
    await tester.pump();
    await tester.tap(find.widgetWithText(OutlinedButton, 'Tutup sesi'));
    await tester.pumpAndSettle();
    expect(
      find.text('Siswa yang belum tercatat akan ditandai Alpa.'),
      findsOneWidget,
    );
    await tester.tap(find.widgetWithText(FilledButton, 'Tutup sesi'));
    await tester.pumpAndSettle();
    verify(() => api.close('sesi-1')).called(1);
    expect(find.byKey(const Key('session-qr')), findsNothing);
  });

  testWidgets('viewers without manage rights get no actions', (tester) async {
    when(() => api.session('sesi-1')).thenAnswer(
      (_) async => SessionDetail.fromJson(
        detailJson(session: sessionJson(canManage: false)),
      ),
    );
    await tester.pumpWidget(app(const SessionPage(sessionId: 'sesi-1')));
    await tester.pumpAndSettle();
    expect(find.text('Tersimpan'), findsNothing);
    expect(find.text('Tutup sesi'), findsNothing);
  });

  testWidgets('scan page posts the scanned code and shows the result', (
    tester,
  ) async {
    when(() => api.scan('qr-value')).thenAnswer(
      (_) async => ScanResult.fromJson({
        'created': true,
        'record': recordJson('sari', status: 'late', source: 'qr'),
        'session': sessionJson(method: 'qr', canManage: false),
      }),
    );
    await tester.pumpWidget(
      app(
        ScanPage(
          scanner: (context, onCode) => TextButton(
            onPressed: () => onCode('qr-value'),
            child: const Text('fake camera'),
          ),
        ),
      ),
    );
    await tester.tap(find.text('fake camera'));
    await tester.pumpAndSettle();
    expect(find.text('Presensi tercatat: Terlambat'), findsOneWidget);
  });

  testWidgets('scan errors are explained', (tester) async {
    when(() => api.scan(any()))
        .thenThrow(const AttendanceException(AttendanceFailure.invalidQr));
    await tester.pumpWidget(
      app(
        ScanPage(
          scanner: (context, onCode) => TextButton(
            onPressed: () => onCode('bad'),
            child: const Text('fake camera'),
          ),
        ),
      ),
    );
    await tester.tap(find.text('fake camera'));
    await tester.pumpAndSettle();
    expect(
      find.text('Kode QR tidak valid atau kedaluwarsa. Pindai kode terbaru.'),
      findsOneWidget,
    );
  });

  void stubMine() {
    when(() => api.myRecap()).thenAnswer(
      (_) async => StatusCounts.fromJson(const {'present': 4, 'total': 4}),
    );
    when(() => api.myRecords()).thenAnswer(
      (_) async => MyRecordPage.fromJson({
        'items': [
          {
            'record': recordJson('sari'),
            'session_id': 'sesi-1',
            'date': '2026-12-14',
            'class': {'id': 'c', 'name': 'X-1'},
            'subject': {'id': 's', 'code': 'MTK', 'name': 'Matematika'},
          },
        ],
        'next_cursor': null,
      }),
    );
  }

  testWidgets('my attendance shows counts and records', (tester) async {
    stubMine();
    await tester.pumpWidget(app(const MyAttendancePage()));
    await tester.pumpAndSettle();
    expect(find.text('Hadir: 4'), findsOneWidget);
    expect(find.text('Matematika'), findsOneWidget);
  });

  Future<void> showSheet(WidgetTester tester) async {
    await tester.pumpWidget(
      app(
        Builder(
          builder: (context) => Scaffold(
            body: Center(
              child: TextButton(
                onPressed: () => OpenSessionSheet.show(
                  context,
                  classSubjectId: 'cs-1',
                  scheduleId: 'slot-1',
                  title: 'Matematika · X-1 · 07:00–08:30',
                ),
                child: const Text('buka'),
              ),
            ),
          ),
        ),
      ),
    );
    await tester.tap(find.text('buka'));
    await tester.pumpAndSettle();
  }

  testWidgets('open session sheet explains a refusal', (tester) async {
    when(
      () => api.openSession(
        classSubjectId: 'cs-1',
        scheduleId: 'slot-1',
        method: AttendanceMethod.qr,
      ),
    ).thenThrow(const AttendanceException(AttendanceFailure.invalidRequest));
    await showSheet(tester);
    await tester.tap(find.text('Kode QR (siswa memindai)'));
    await tester.pumpAndSettle();
    expect(
      find.text(attendanceMessage(AttendanceFailure.invalidRequest)),
      findsOneWidget,
    );
  });

  group('layout', () {
    for (final device in devices) {
      testWidgets('open session sheet fits a ${device.name}', (tester) async {
        useDevice(tester, device);
        await showSheet(tester);
        expectNoOverflow(tester);
        final qr = tester.getRect(find.text('Kode QR (siswa memindai)'));
        expect(
          qr.bottom,
          lessThanOrEqualTo(device.size.height - device.padding.bottom),
        );
      });

      testWidgets('session page fits a ${device.name}', (tester) async {
        useDevice(tester, device);
        stubSession();
        await tester.pumpWidget(app(const SessionPage(sessionId: 'sesi-1')));
        await tester.pump();
        await tester.pump();
        expectNoOverflow(tester);
        // Actions stay above the home indicator.
        final save = tester.getRect(find.text('Tersimpan'));
        expect(
          save.bottom,
          lessThanOrEqualTo(device.size.height - device.padding.bottom),
        );
      });

      testWidgets('my attendance fits a ${device.name}', (tester) async {
        useDevice(tester, device);
        stubMine();
        await tester.pumpWidget(app(const MyAttendancePage()));
        await tester.pumpAndSettle();
        expectNoOverflow(tester);
      });

      testWidgets('scan result fits a ${device.name}', (tester) async {
        useDevice(tester, device);
        when(() => api.scan('v')).thenAnswer(
          (_) async => ScanResult.fromJson({
            'created': true,
            'record': recordJson('sari', source: 'qr'),
            'session': sessionJson(method: 'qr', canManage: false),
          }),
        );
        await tester.pumpWidget(
          app(
            ScanPage(
              scanner: (context, onCode) => TextButton(
                onPressed: () => onCode('v'),
                child: const Text('fake camera'),
              ),
            ),
          ),
        );
        await tester.tap(find.text('fake camera'));
        await tester.pumpAndSettle();
        expectNoOverflow(tester);
      });
    }

    testWidgets('session content is capped on tablets', (tester) async {
      useDevice(tester, devices[2]);
      stubSession();
      await tester.pumpWidget(app(const SessionPage(sessionId: 'sesi-1')));
      await tester.pump();
      await tester.pump();
      expect(tester.getSize(find.byType(ListView)).width, 720);
    });
  });
}
