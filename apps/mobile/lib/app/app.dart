import 'dart:async';

import 'package:dio/dio.dart';

import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../core/network/api_client.dart';
import '../core/config/env.dart';
import '../core/network/auth_interceptor.dart';
import '../core/realtime/realtime_client.dart';
import '../features/assignments/data/assignments_api.dart';
import '../features/assignments/data/file_transfer.dart';
import '../features/attendance/data/attendance_api.dart';
import '../features/auth/data/auth_api.dart';
import '../features/auth/data/token_store.dart';
import '../features/auth/presentation/auth_cubit.dart';
import '../features/grades/data/grades_api.dart';
import '../features/guardians/data/guardians_api.dart';
import '../features/leave/data/leave_api.dart';
import '../features/announcements/data/announcements_api.dart';
import '../features/notifications/data/notifications_api.dart';
import '../features/notifications/data/push_token_source.dart';
import '../features/notifications/presentation/notifications_cubit.dart';
import '../features/schedule/data/schedule_api.dart';
import '../features/system/data/health_repository.dart';
import '../features/system/presentation/health_cubit.dart';
import 'router.dart';
import 'theme.dart';

class EduTracerApp extends StatefulWidget {
  const EduTracerApp({
    super.key,
    required this.api,
    required this.tokens,
    this.pushTokens = const NoopPushTokenSource(),
  });

  final ApiClient api;
  final TokenStore tokens;

  /// Firebase is not configured yet; see [PushTokenSource].
  final PushTokenSource pushTokens;

  @override
  State<EduTracerApp> createState() => _EduTracerAppState();
}

class _EduTracerAppState extends State<EduTracerApp> {
  late final AuthApi _authApi = AuthApi(widget.api.plain);
  late final AuthCubit _auth = AuthCubit(_authApi, widget.tokens)..restore();
  late final HealthCubit _health = HealthCubit(HealthRepository(widget.api))
    ..check();
  late final ScheduleApi _scheduleApi = ScheduleApi(widget.api.dio);
  late final AttendanceApi _attendanceApi = AttendanceApi(widget.api.dio);
  late final AssignmentsApi _assignmentsApi = AssignmentsApi(widget.api.dio);

  /// Presigned object-storage requests: no base URL, no auth interceptor.
  late final FileTransfer _files = FileTransfer(
    _assignmentsApi,
    Dio(
      BaseOptions(
        connectTimeout: const Duration(seconds: 10),
        sendTimeout: const Duration(minutes: 2),
        receiveTimeout: const Duration(seconds: 30),
      ),
    ),
  );
  late final GradesApi _gradesApi = GradesApi(
    widget.api.dio,
    opener: const LauncherUrlOpener(),
  );
  late final GuardiansApi _guardiansApi = GuardiansApi(widget.api.dio);
  late final LeaveApi _leaveApi = LeaveApi(widget.api.dio);
  late final AnnouncementsApi _announcementsApi = AnnouncementsApi(
    widget.api.dio,
  );
  late final NotificationsApi _notificationsApi = NotificationsApi(
    widget.api.dio,
  );
  late final RealtimeClient _realtime = RealtimeClient(
    uri: RealtimeClient.wsUri(Env.apiBaseUrl),
    accessToken: () async => (await widget.tokens.read())?.accessToken,
  );
  late final NotificationsCubit _notifications = NotificationsCubit(
    _notificationsApi,
    events: _realtime.events,
  );
  late final GoRouter _router = buildRouter(_auth);
  late final StreamSubscription<AuthState> _authSub;
  String? _connectedSchool;

  @override
  void initState() {
    super.initState();
    widget.api.dio.interceptors.add(
      AuthInterceptor(
        store: widget.tokens,
        refresh: _authApi.refresh,
        onSessionExpired: _auth.sessionExpired,
        retryDio: widget.api.plain,
      ),
    );
    _authSub = _auth.stream.listen(_onAuth);
  }

  /// Realtime, notifications and push registration follow the session: on
  /// for a signed-in user with a school, restarted when the school changes.
  Future<void> _onAuth(AuthState state) async {
    final school = switch (state) {
      Authenticated(:final me) => me.activeSchoolId,
      _ => null,
    };
    if (school == _connectedSchool) return;
    _connectedSchool = school;
    if (school == null) {
      await _realtime.stop();
      return;
    }
    await _realtime.start();
    await _notifications.load();
    final pushToken = await widget.pushTokens.token();
    if (pushToken != null) {
      try {
        await _notificationsApi.registerDevice(
          pushToken,
          widget.pushTokens.platform,
        );
      } on NotificationsException {
        // Retried on the next sign-in or school switch.
      }
    }
  }

  @override
  void dispose() {
    _authSub.cancel();
    _realtime.dispose();
    _notifications.close();
    _router.dispose();
    _auth.close();
    _health.close();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return MultiRepositoryProvider(
      providers: [
        RepositoryProvider.value(value: _scheduleApi),
        RepositoryProvider.value(value: _attendanceApi),
        RepositoryProvider.value(value: _assignmentsApi),
        RepositoryProvider.value(value: _files),
        RepositoryProvider.value(value: _gradesApi),
        RepositoryProvider.value(value: _guardiansApi),
        RepositoryProvider.value(value: _leaveApi),
        RepositoryProvider.value(value: _announcementsApi),
        RepositoryProvider.value(value: _notificationsApi),
        RepositoryProvider<RealtimeClient?>.value(value: _realtime),
      ],
      child: MultiBlocProvider(
        providers: [
          BlocProvider.value(value: _auth),
          BlocProvider.value(value: _health),
          BlocProvider.value(value: _notifications),
        ],
        child: MaterialApp.router(
          title: 'EduTracer',
          theme: buildTheme(Brightness.light),
          darkTheme: buildTheme(Brightness.dark),
          routerConfig: _router,
        ),
      ),
    );
  }
}
