import 'dart:async';

import 'package:dio/dio.dart';
import 'package:edutracer/core/realtime/realtime_client.dart';
import 'package:edutracer/features/notifications/data/notification_models.dart';
import 'package:edutracer/features/notifications/data/notifications_api.dart';
import 'package:edutracer/features/notifications/presentation/notifications_cubit.dart';
import 'package:edutracer/features/notifications/presentation/notifications_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import '../../support/fake_adapter.dart';
import '../../support/layout.dart';

class _MockApi extends Mock implements NotificationsApi {}

Map<String, Object?> notificationJson(String id, {bool read = false}) => {
  'id': id,
  'kind': 'attendance.recorded',
  'title': 'Presensi Matematika',
  'body': 'Hadir · Senin, 14 Desember 2026 · Kelas X-1',
  'data': {'session_id': 'sesi-1'},
  'read_at': read ? '2026-12-14T02:00:00Z' : null,
  'created_at': '2026-12-14T01:00:00Z',
};

void main() {
  test('api lists, marks read and registers devices', () async {
    final adapter = FakeAdapter((options) async {
      if (options.path == '/v1/notifications') {
        return FakeResponse(200, {
          'items': [notificationJson('n1')],
          'next_cursor': null,
          'unread_count': 1,
        });
      }
      return const FakeResponse(204);
    });
    final api = NotificationsApi(
      Dio(BaseOptions(baseUrl: 'http://api.test'))..httpClientAdapter = adapter,
    );
    final page = await api.list();
    expect(page.unreadCount, 1);
    expect(page.items.single.isRead, isFalse);
    await api.markRead('n1');
    await api.registerDevice('fcm-token', 'android');
    await api.unregisterDevice('fcm-token');
    expect(adapter.seen.map((s) => s.path), [
      '/v1/notifications',
      '/v1/notifications/n1/read',
      '/v1/devices',
      '/v1/devices/unregister',
    ]);
    expect(adapter.seen[2].body, {'token': 'fcm-token', 'platform': 'android'});
  });

  group('cubit', () {
    late _MockApi api;
    setUp(() {
      api = _MockApi();
      when(() => api.list()).thenAnswer(
        (_) async => NotificationPage.fromJson({
          'items': [notificationJson('n1'), notificationJson('n0', read: true)],
          'next_cursor': null,
          'unread_count': 1,
        }),
      );
      when(() => api.markRead(any())).thenAnswer((_) async {});
      when(() => api.markAllRead()).thenAnswer((_) async {});
    });

    test('loads, marks read and receives realtime notifications', () async {
      final events = StreamController<RealtimeEvent>();
      addTearDown(events.close);
      final cubit = NotificationsCubit(api, events: events.stream);
      addTearDown(cubit.close);
      await cubit.load();
      expect(cubit.state.unreadCount, 1);

      await cubit.markRead(cubit.state.items.first);
      expect(cubit.state.unreadCount, 0);
      verify(() => api.markRead('n1')).called(1);

      events.add(
        RealtimeEvent('notification.created', 's1', notificationJson('n2')),
      );
      await Future<void>.delayed(Duration.zero);
      expect(cubit.state.items.first.id, 'n2');
      expect(cubit.state.unreadCount, 1);

      await cubit.markAllRead();
      expect(cubit.state.items.every((n) => n.isRead), isTrue);
    });

    for (final device in devices) {
      testWidgets('page fits a ${device.name}', (tester) async {
        useDevice(tester, device);
        final cubit = NotificationsCubit(api);
        addTearDown(cubit.close);
        await cubit.load();
        await tester.pumpWidget(
          BlocProvider.value(
            value: cubit,
            child: const MaterialApp(home: NotificationsPage()),
          ),
        );
        await tester.pumpAndSettle();
        expect(find.text('Presensi Matematika'), findsNWidgets(2));
        expectNoOverflow(tester);
      });
    }
  });
}
