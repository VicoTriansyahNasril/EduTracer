import 'package:flutter/material.dart';

import '../data/grade_models.dart';
import '../data/grades_api.dart';

/// Failure text with a retry button.
class GradeErrorView extends StatelessWidget {
  const GradeErrorView({
    super.key,
    required this.failure,
    required this.onRetry,
    this.center = true,
  });

  final GradeFailure failure;
  final VoidCallback onRetry;

  /// False inside a list (no centering, no own scroll view).
  final bool center;

  @override
  Widget build(BuildContext context) {
    final content = Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(gradeMessage(failure), textAlign: TextAlign.center),
        const SizedBox(height: 12),
        OutlinedButton(onPressed: onRetry, child: const Text('Coba lagi')),
      ],
    );
    if (!center) {
      return Padding(padding: const EdgeInsets.all(24), child: content);
    }
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(24),
        child: content,
      ),
    );
  }
}

/// A centered, scrollable message (empty states).
class MessageView extends StatelessWidget {
  const MessageView(this.message, {super.key});

  final String message;

  @override
  Widget build(BuildContext context) => Center(
    child: SingleChildScrollView(
      padding: const EdgeInsets.all(24),
      child: Text(message, textAlign: TextAlign.center),
    ),
  );
}

/// A large average with its label, e.g. on top of "Nilai saya".
class AverageCard extends StatelessWidget {
  const AverageCard({super.key, required this.label, required this.average});

  final String label;
  final double? average;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Card(
      color: theme.colorScheme.primaryContainer,
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Row(
          children: [
            Expanded(
              child: Text(
                label,
                style: theme.textTheme.titleMedium?.copyWith(
                  color: theme.colorScheme.onPrimaryContainer,
                ),
              ),
            ),
            const SizedBox(width: 12),
            Flexible(
              child: FittedBox(
                fit: BoxFit.scaleDown,
                child: Text(
                  formatAverage(average),
                  style: theme.textTheme.headlineMedium?.copyWith(
                    color: theme.colorScheme.onPrimaryContainer,
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
