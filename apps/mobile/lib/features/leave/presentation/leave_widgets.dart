import 'package:flutter/material.dart';

import '../data/leave_api.dart';
import '../data/leave_models.dart';

/// Status as a small colored label.
class LeaveStatusChip extends StatelessWidget {
  const LeaveStatusChip({super.key, required this.status});

  final LeaveStatus status;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final (bg, fg) = switch (status) {
      LeaveStatus.pending => (
        scheme.tertiaryContainer,
        scheme.onTertiaryContainer,
      ),
      LeaveStatus.approved => (
        scheme.primaryContainer,
        scheme.onPrimaryContainer,
      ),
      LeaveStatus.rejected => (scheme.errorContainer, scheme.onErrorContainer),
      LeaveStatus.cancelled => (
        scheme.surfaceContainerHighest,
        scheme.onSurfaceVariant,
      ),
    };
    return DecoratedBox(
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(8),
      ),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
        child: Text(
          status.label,
          style: Theme.of(context).textTheme.labelMedium?.copyWith(color: fg),
        ),
      ),
    );
  }
}

/// Centered message with a retry button, scrollable on short screens.
class LeaveErrorView extends StatelessWidget {
  const LeaveErrorView({
    super.key,
    required this.failure,
    required this.onRetry,
  });

  final LeaveFailure failure;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) => Center(
    child: SingleChildScrollView(
      padding: const EdgeInsets.all(24),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(leaveMessage(failure), textAlign: TextAlign.center),
          const SizedBox(height: 12),
          OutlinedButton(onPressed: onRetry, child: const Text('Coba lagi')),
        ],
      ),
    ),
  );
}
