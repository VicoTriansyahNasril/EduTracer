import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../app/router.dart';
import '../../../core/ui/responsive.dart';
import '../data/assignment_models.dart';
import '../data/assignments_api.dart';
import 'assignment_detail_cubit.dart';
import 'assignments_page.dart' show ProgressChip;
import 'attachment_tile.dart';

/// One assignment. Students see their submission / grade and submit;
/// teachers see counts, open the submissions and (managers) edit/delete.
class AssignmentDetailPage extends StatelessWidget {
  const AssignmentDetailPage({
    super.key,
    required this.id,
    this.now,
    this.studentId,
  });

  final String id;
  final DateTime? now;

  /// A linked child's view (parents): read only, without files.
  final String? studentId;

  @override
  Widget build(BuildContext context) {
    return BlocProvider(
      create: (context) => AssignmentDetailCubit(
        context.read<AssignmentsApi>(),
        id,
        studentId: studentId,
      )..load(),
      child: BlocConsumer<AssignmentDetailCubit, AssignmentDetailState>(
        listener: (context, state) {
          if (state is! DetailLoaded) return;
          if (state.deleted) {
            Navigator.of(context).pop(true);
          } else if (state.error case final error?) {
            ScaffoldMessenger.of(
              context,
            ).showSnackBar(SnackBar(content: Text(assignmentMessage(error))));
          }
        },
        builder: (context, state) {
          final detail = state is DetailLoaded ? state.detail : null;
          final time = now ?? DateTime.now();
          return Scaffold(
            appBar: AppBar(
              title: const Text('Detail Tugas'),
              actions: [
                if (detail != null && detail.canManage) ...[
                  IconButton(
                    tooltip: 'Ubah tugas',
                    icon: const Icon(Icons.edit_outlined),
                    onPressed: () async {
                      final saved = await context.push<bool>(
                        Routes.assignmentEdit(id),
                      );
                      if ((saved ?? false) && context.mounted) {
                        await context.read<AssignmentDetailCubit>().load();
                      }
                    },
                  ),
                  IconButton(
                    tooltip: 'Hapus tugas',
                    icon: const Icon(Icons.delete_outline),
                    onPressed: () => _confirmDelete(context),
                  ),
                ],
              ],
            ),
            body: switch (state) {
              DetailLoading() => const Center(
                child: CircularProgressIndicator(),
              ),
              DetailFailed(:final failure) => ResponsiveBody(
                child: AssignmentErrorView(
                  failure: failure,
                  onRetry: context.read<AssignmentDetailCubit>().load,
                ),
              ),
              DetailLoaded(:final detail) => ResponsiveBody(
                bottom: false,
                child: _Body(
                  detail: detail,
                  now: time,
                  child: studentId != null,
                ),
              ),
            },
            bottomNavigationBar: detail == null || studentId != null
                ? null
                : _actions(context, detail, time),
          );
        },
      ),
    );
  }

  Widget? _actions(BuildContext context, AssignmentDetail d, DateTime now) {
    Future<void> go(String route) async {
      final changed = await context.push<bool>(route);
      if ((changed ?? false) && context.mounted) {
        await context.read<AssignmentDetailCubit>().load();
      }
    }

    if (d.canReview) {
      return BottomActions(
        children: [
          FilledButton.icon(
            key: const Key('open-submissions'),
            onPressed: () => go(Routes.assignmentSubmissions(id)),
            icon: const Icon(Icons.assignment_turned_in_outlined),
            label: const Text('Lihat pengumpulan'),
          ),
        ],
      );
    }
    if (!d.canSubmit(now)) return null;
    return BottomActions(
      children: [
        FilledButton.icon(
          key: const Key('submit'),
          onPressed: () => go(Routes.assignmentSubmit(id)),
          icon: const Icon(Icons.upload_file),
          label: Text(
            d.mySubmission == null ? 'Kumpulkan tugas' : 'Kumpulkan ulang',
          ),
        ),
      ],
    );
  }

  Future<void> _confirmDelete(BuildContext context) async {
    final cubit = context.read<AssignmentDetailCubit>();
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Hapus tugas?'),
        content: const Text('Tugas dan lampirannya akan dihapus.'),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('Batal'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('Hapus'),
          ),
        ],
      ),
    );
    if (ok ?? false) await cubit.delete();
  }
}

class _Body extends StatelessWidget {
  const _Body({required this.detail, required this.now, required this.child});

  final AssignmentDetail detail;
  final DateTime now;

  /// A parent following a child: files are not downloadable.
  final bool child;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final a = detail.assignment;
    final counts = detail.counts;
    final mine = detail.mySubmission;
    return ListView(
      padding: EdgeInsets.fromLTRB(
        16,
        16,
        16,
        16 + MediaQuery.paddingOf(context).bottom,
      ),
      children: [
        Text(a.title, style: theme.textTheme.titleLarge),
        const SizedBox(height: 4),
        Text('${a.subjectName} · Kelas ${a.className}'),
        if (a.teacherName case final t?) Text('Guru: $t'),
        const SizedBox(height: 12),
        Wrap(
          spacing: 16,
          runSpacing: 4,
          children: [
            Text('Tenggat ${formatDateTime(a.dueAt)}'),
            Text('Nilai maksimum ${a.maxScore}'),
            if (!a.allowLate) const Text('Tidak menerima keterlambatan'),
          ],
        ),
        if (a.description case final text?) ...[
          const SizedBox(height: 16),
          SelectableText(text),
        ],
        if (detail.attachments.isNotEmpty && !child) ...[
          const SizedBox(height: 16),
          Text('Lampiran', style: theme.textTheme.titleMedium),
          for (final f in detail.attachments) AttachmentTile(attachment: f),
        ],
        if (counts != null) ...[
          const SizedBox(height: 16),
          Card(
            child: ListTile(
              leading: const Icon(Icons.groups_outlined),
              title: Text(
                '${counts.submitted} dari ${counts.students} siswa '
                'mengumpulkan',
              ),
              subtitle: Text('${counts.graded} sudah dinilai'),
            ),
          ),
        ],
        if (!detail.canReview) ...[
          const SizedBox(height: 16),
          Row(
            children: [
              Expanded(
                child: Text(
                  child ? 'Pengumpulan anak' : 'Pengumpulan saya',
                  style: theme.textTheme.titleMedium,
                ),
              ),
              ProgressChip(progress: detail.progress(now)),
            ],
          ),
          if (mine != null) ...[
            const SizedBox(height: 8),
            Text('Dikumpulkan ${formatDateTime(mine.submittedAt)}'),
            if (mine.note case final note?) ...[
              const SizedBox(height: 8),
              Text(note),
            ],
            if (!child)
              for (final f in mine.attachments) AttachmentTile(attachment: f),
            if (mine.isGraded) ...[
              const SizedBox(height: 8),
              Card(
                child: ListTile(
                  leading: const Icon(Icons.grade_outlined),
                  title: Text('Nilai ${mine.score}/${a.maxScore}'),
                  subtitle: mine.feedback == null ? null : Text(mine.feedback!),
                ),
              ),
            ],
          ] else if (!detail.canSubmit(now))
            const Padding(
              padding: EdgeInsets.only(top: 8),
              child: Text('Tenggat sudah lewat.'),
            ),
        ],
      ],
    );
  }
}
