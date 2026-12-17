import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import 'health_cubit.dart';

/// M0 landing screen: shows whether the API is reachable.
/// Replaced by role-based home screens (parent / teacher / student) in M1+.
class HomePage extends StatelessWidget {
  const HomePage({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('EduTracer')),
      body: Center(
        child: BlocBuilder<HealthCubit, HealthState>(
          builder: (context, state) => switch (state) {
            HealthChecking() => const CircularProgressIndicator(),
            HealthOnline(:final version) => _Status(
              icon: Icons.cloud_done_outlined,
              text: 'Server terhubung (v$version)',
            ),
            HealthOffline() => _Status(
              icon: Icons.cloud_off_outlined,
              text: 'Server tidak dapat dihubungi',
              onRetry: () => context.read<HealthCubit>().check(),
            ),
          },
        ),
      ),
    );
  }
}

class _Status extends StatelessWidget {
  const _Status({required this.icon, required this.text, this.onRetry});

  final IconData icon;
  final String text;
  final VoidCallback? onRetry;

  @override
  Widget build(BuildContext context) {
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        Icon(icon, size: 48),
        const SizedBox(height: 12),
        Text(text, style: Theme.of(context).textTheme.titleMedium),
        if (onRetry != null) ...[
          const SizedBox(height: 12),
          FilledButton(onPressed: onRetry, child: const Text('Coba lagi')),
        ],
      ],
    );
  }
}
