import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../app/router.dart';
import '../../../core/ui/responsive.dart';
import '../../auth/data/auth_models.dart';
import '../data/assignment_models.dart';
import '../data/assignments_api.dart';
import 'assignments_cubit.dart';
import 'attachment_tile.dart';

/// "Tugas" (teachers: assignments they manage or review, with a create
/// button) or "Tugas Saya" (students: their classes' assignments with their
/// progress).
class AssignmentsPage extends StatelessWidget {
  const AssignmentsPage({
    super.key,
    required this.role,
    this.now,
    this.studentId,
  });

  final SchoolRole role;

  /// A linked child's assignments (parents, read only).
  final String? studentId;

  /// Defaults to the current time; injectable for tests.
  final DateTime? now;

  static String titleFor(SchoolRole role) =>
      role == SchoolRole.student ? 'Tugas Saya' : 'Tugas';

  @override
  Widget build(BuildContext context) {
    final teacher = role != SchoolRole.student;
    return BlocProvider(
      create: (context) =>
          AssignmentsCubit(context.read<AssignmentsApi>(), studentId: studentId)
            ..load(),
      child: Builder(
        builder: (context) => Scaffold(
          appBar: AppBar(
            title: Text(studentId == null ? titleFor(role) : 'Tugas Anak'),
          ),
          floatingActionButton: teacher
              ? FloatingActionButton.extended(
                  onPressed: () async {
                    final created = await context.push<bool>(
                      Routes.assignmentNew,
                    );
                    if ((created ?? false) && context.mounted) {
                      await context.read<AssignmentsCubit>().load();
                    }
                  },
                  icon: const Icon(Icons.add),
                  label: const Text('Buat tugas'),
                )
              : null,
          body: ResponsiveBody(
            // The FAB sits above the home indicator; the list pads for it.
            child: BlocBuilder<AssignmentsCubit, AssignmentsState>(
              builder: (context, state) => switch (state) {
                AssignmentsLoading() => const Center(
                  child: CircularProgressIndicator(),
                ),
                AssignmentsFailed(:final failure) => AssignmentErrorView(
                  failure: failure,
                  onRetry: context.read<AssignmentsCubit>().load,
                ),
                AssignmentsLoaded(:final items) when items.isEmpty => Center(
                  child: SingleChildScrollView(
                    padding: const EdgeInsets.all(24),
                    child: Text(
                      teacher
                          ? 'Belum ada tugas. Ketuk "Buat tugas" untuk '
                                'membuat yang pertama.'
                          : 'Belum ada tugas.',
                      textAlign: TextAlign.center,
                    ),
                  ),
                ),
                AssignmentsLoaded() => _List(
                  state: state,
                  teacher: teacher,
                  now: now ?? DateTime.now(),
                ),
              },
            ),
          ),
        ),
      ),
    );
  }
}

class _List extends StatelessWidget {
  const _List({required this.state, required this.teacher, required this.now});

  final AssignmentsLoaded state;
  final bool teacher;
  final DateTime now;

  @override
  Widget build(BuildContext context) {
    final cubit = context.read<AssignmentsCubit>();
    return RefreshIndicator(
      onRefresh: cubit.load,
      child: NotificationListener<ScrollNotification>(
        onNotification: (n) {
          if (n.metrics.extentAfter < 200) cubit.loadMore();
          return false;
        },
        child: ListView.separated(
          padding: EdgeInsets.only(bottom: teacher ? 96 : 16),
          itemCount: state.items.length + (state.loadingMore ? 1 : 0),
          separatorBuilder: (_, _) => const Divider(height: 1),
          itemBuilder: (context, i) {
            if (i == state.items.length) {
              return const Padding(
                padding: EdgeInsets.all(16),
                child: Center(child: CircularProgressIndicator()),
              );
            }
            return _Tile(item: state.items[i], teacher: teacher, now: now);
          },
        ),
      ),
    );
  }
}

class _Tile extends StatelessWidget {
  const _Tile({required this.item, required this.teacher, required this.now});

  final AssignmentSummary item;
  final bool teacher;
  final DateTime now;

  @override
  Widget build(BuildContext context) {
    final a = item.assignment;
    final counts = item.counts;
    final trailing = teacher
        ? (counts == null
              ? null
              : Text(
                  '${counts.submitted}/${counts.students}',
                  semanticsLabel:
                      '${counts.submitted} dari ${counts.students} '
                      'mengumpulkan',
                ))
        : ProgressChip(progress: item.progress(now));
    return ListTile(
      title: Text(a.title, maxLines: 2, overflow: TextOverflow.ellipsis),
      subtitle: Text(
        '${a.subjectName} · Kelas ${a.className}\n'
        'Tenggat ${formatDateTime(a.dueAt)}',
      ),
      isThreeLine: true,
      trailing: trailing,
      onTap: () async {
        await context.push(
          Routes.assignment(
            a.id,
            studentId: context.read<AssignmentsCubit>().studentId,
          ),
        );
        if (context.mounted) await context.read<AssignmentsCubit>().load();
      },
    );
  }
}

/// Student progress as a small colored label.
class ProgressChip extends StatelessWidget {
  const ProgressChip({super.key, required this.progress});

  final StudentProgress progress;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final (bg, fg) = switch (progress) {
      StudentProgress.graded => (
        scheme.primaryContainer,
        scheme.onPrimaryContainer,
      ),
      StudentProgress.submitted => (
        scheme.secondaryContainer,
        scheme.onSecondaryContainer,
      ),
      StudentProgress.late => (
        scheme.tertiaryContainer,
        scheme.onTertiaryContainer,
      ),
      StudentProgress.overdue => (
        scheme.errorContainer,
        scheme.onErrorContainer,
      ),
      StudentProgress.notSubmitted => (
        scheme.surfaceContainerHighest,
        scheme.onSurfaceVariant,
      ),
    };
    return ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 120),
      child: DecoratedBox(
        decoration: BoxDecoration(
          color: bg,
          borderRadius: BorderRadius.circular(8),
        ),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
          child: Text(
            progress.label,
            style: Theme.of(context).textTheme.labelSmall?.copyWith(color: fg),
            textAlign: TextAlign.center,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
          ),
        ),
      ),
    );
  }
}
