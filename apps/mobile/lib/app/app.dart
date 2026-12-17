import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../core/network/api_client.dart';
import '../features/system/data/health_repository.dart';
import '../features/system/presentation/health_cubit.dart';
import 'router.dart';
import 'theme.dart';

class EduTracerApp extends StatefulWidget {
  const EduTracerApp({super.key, required this.api});

  final ApiClient api;

  @override
  State<EduTracerApp> createState() => _EduTracerAppState();
}

class _EduTracerAppState extends State<EduTracerApp> {
  late final GoRouter _router = buildRouter();

  @override
  Widget build(BuildContext context) {
    return RepositoryProvider(
      create: (_) => HealthRepository(widget.api),
      child: BlocProvider(
        create: (context) =>
            HealthCubit(context.read<HealthRepository>())..check(),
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
