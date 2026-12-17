import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../core/network/api_client.dart';
import '../core/network/auth_interceptor.dart';
import '../features/auth/data/auth_api.dart';
import '../features/auth/data/token_store.dart';
import '../features/auth/presentation/auth_cubit.dart';
import '../features/schedule/data/schedule_api.dart';
import '../features/system/data/health_repository.dart';
import '../features/system/presentation/health_cubit.dart';
import 'router.dart';
import 'theme.dart';

class EduTracerApp extends StatefulWidget {
  const EduTracerApp({super.key, required this.api, required this.tokens});

  final ApiClient api;
  final TokenStore tokens;

  @override
  State<EduTracerApp> createState() => _EduTracerAppState();
}

class _EduTracerAppState extends State<EduTracerApp> {
  late final AuthApi _authApi = AuthApi(widget.api.plain);
  late final AuthCubit _auth = AuthCubit(_authApi, widget.tokens)..restore();
  late final HealthCubit _health = HealthCubit(HealthRepository(widget.api))
    ..check();
  late final ScheduleApi _scheduleApi = ScheduleApi(widget.api.dio);
  late final GoRouter _router = buildRouter(_auth);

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
  }

  @override
  void dispose() {
    _router.dispose();
    _auth.close();
    _health.close();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return RepositoryProvider.value(
      value: _scheduleApi,
      child: MultiBlocProvider(
        providers: [
          BlocProvider.value(value: _auth),
          BlocProvider.value(value: _health),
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
