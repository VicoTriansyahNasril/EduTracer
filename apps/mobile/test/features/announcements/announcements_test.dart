import 'package:dio/dio.dart';
import 'package:edutracer/app/router.dart';
import 'package:edutracer/features/announcements/data/announcement_models.dart';
import 'package:edutracer/features/announcements/data/announcements_api.dart';
import 'package:edutracer/features/announcements/presentation/announcements_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:mocktail/mocktail.dart';

import '../../support/fake_adapter.dart';
import '../../support/layout.dart';

class _MockApi extends Mock implements AnnouncementsApi {}

Map<String, Object?> summaryJson(int i, {String title = 'Libur'}) => {
  'id': 'a$i',
  'audience': 'parents',
  'title': '$title $i',
  'excerpt': 'Sekolah libur. ' * 10,
  'published_at': '2026-12-1${i % 10}T01:00:00Z',
};

Map<String, Object?> detailJson({String body = 'Isi pengumuman.'}) => {
  'id': 'a1',
  'audience': 'parents',
  'title': 'Rapat Orang Tua Murid Kelas X Semester Ganjil 2026/2027',
  'body': body,
  'published_at': '2026-12-14T01:00:00Z',
  'author': {'id': 'u1', 'name': 'Kepala Sekolah'},
};

void main() {
  group('api', () {
    test('list pages with a cursor and detail parses the author', () async {
      late RequestOptions last;
      final adapter = FakeAdapter((o) async {
        last = o;
        return o.path == '/v1/announcements'
            ? FakeResponse(200, {
                'items': [summaryJson(1)],
                'next_cursor': 'a1',
              })
            : FakeResponse(200, detailJson());
      });
      final api = AnnouncementsApi(
        Dio(BaseOptions(baseUrl: 'http://api.test'))
          ..httpClientAdapter = adapter,
      );
      final page = await api.list(cursor: 'a9');
      expect(last.queryParameters, {'cursor': 'a9'});
      expect(page.items.single.audience, Audience.parents);
      expect(page.nextCursor, 'a1');
      final a = await api.detail('a1');
      expect(a.author, 'Kepala Sekolah');
    });

    test('404 maps to notFound', () async {
      final api = AnnouncementsApi(
        Dio(BaseOptions(baseUrl: 'http://api.test'))
          ..httpClientAdapter = FakeAdapter(
            (_) async => FakeResponse(404, problem('not-found', 404)),
          ),
      );
      expect(
        () => api.detail('x'),
        throwsA(
          isA<AnnouncementException>().having(
            (e) => e.failure,
            'failure',
            AnnouncementFailure.notFound,
          ),
        ),
      );
    });
  });

  late _MockApi api;

  setUp(() => api = _MockApi());

  Widget app(Widget home) => RepositoryProvider<AnnouncementsApi>.value(
    value: api,
    child: MaterialApp(home: home),
  );

  testWidgets('list opens the detail', (tester) async {
    when(() => api.list()).thenAnswer(
      (_) async => AnnouncementPage([
        AnnouncementSummary.fromJson(summaryJson(1)),
      ], null),
    );
    when(() => api.detail('a1'))
        .thenAnswer((_) async => Announcement.fromJson(detailJson()));
    final router = GoRouter(
      routes: [
        GoRoute(path: '/', builder: (_, _) => const AnnouncementsPage()),
        GoRoute(
          path: Routes.announcementPattern,
          builder: (_, s) =>
              AnnouncementDetailPage(id: s.pathParameters['id']!),
        ),
      ],
    );
    await tester.pumpWidget(
      RepositoryProvider<AnnouncementsApi>.value(
        value: api,
        child: MaterialApp.router(routerConfig: router),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.text('Libur 1'));
    await tester.pumpAndSettle();
    expect(find.text('Isi pengumuman.'), findsOneWidget);
    expect(find.textContaining('Kepala Sekolah'), findsOneWidget);
  });

  testWidgets('empty list explains itself', (tester) async {
    when(() => api.list())
        .thenAnswer((_) async => const AnnouncementPage([], null));
    await tester.pumpWidget(app(const AnnouncementsPage()));
    await tester.pumpAndSettle();
    expect(find.text('Belum ada pengumuman.'), findsOneWidget);
  });

  for (final device in devices) {
    testWidgets('announcements fit a ${device.name}', (tester) async {
      useDevice(tester, device);
      when(() => api.list()).thenAnswer(
        (_) async => AnnouncementPage([
          for (var i = 0; i < 15; i++)
            AnnouncementSummary.fromJson(
              summaryJson(i, title: 'Pengumuman dengan judul yang panjang'),
            ),
        ], null),
      );
      await tester.pumpWidget(app(const AnnouncementsPage()));
      await tester.pumpAndSettle();
      expectNoOverflow(tester);
      final last = find.text('Pengumuman dengan judul yang panjang 14');
      await tester.scrollUntilVisible(
        last,
        200,
        scrollable: find.byType(Scrollable).first,
      );
      await tester.pumpAndSettle();
      expectInsideSafeArea(tester, last, device);
    });

    testWidgets('announcement fits a ${device.name}', (tester) async {
      useDevice(tester, device);
      when(() => api.detail('a1')).thenAnswer(
        (_) async => Announcement.fromJson(
          detailJson(body: 'Paragraf panjang pengumuman. ' * 80),
        ),
      );
      await tester.pumpWidget(app(const AnnouncementDetailPage(id: 'a1')));
      await tester.pumpAndSettle();
      expectNoOverflow(tester);
      expectInsideSafeArea(
        tester,
        find.text('Rapat Orang Tua Murid Kelas X Semester Ganjil 2026/2027'),
        device,
      );
    });
  }
}
