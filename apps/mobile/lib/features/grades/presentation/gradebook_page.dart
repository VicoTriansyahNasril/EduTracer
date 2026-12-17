import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../app/router.dart';
import '../../../core/ui/responsive.dart';
import '../data/grade_models.dart';
import '../data/grades_api.dart';
import 'grade_widgets.dart';
import 'gradebook_cubit.dart';

/// "Nilai" for teachers: grade items of a class subject in a term, with a
/// button to add one.
class GradebookPage extends StatelessWidget {
  const GradebookPage({super.key, this.today});

  /// Defaults to now; injectable for tests.
  final DateTime? today;

  @override
  Widget build(BuildContext context) => BlocProvider(
    create: (context) =>
        GradebookCubit(context.read<GradesApi>(), today: today)..load(),
    child: BlocBuilder<GradebookCubit, GradebookState>(
      builder: (context, state) {
        final cubit = context.read<GradebookCubit>();
        final canAdd =
            !state.loading && state.target != null && state.term != null;
        return Scaffold(
          appBar: AppBar(title: const Text('Nilai')),
          floatingActionButton: canAdd
              ? FloatingActionButton.extended(
                  onPressed: () async {
                    final created = await context.push<bool>(
                      Routes.gradeItemNew(
                        classSubjectId: state.target!.id,
                        termId: state.term!.id,
                      ),
                    );
                    if ((created ?? false) && context.mounted) {
                      await cubit.refresh();
                    }
                  },
                  icon: const Icon(Icons.add),
                  label: const Text('Tambah item nilai'),
                )
              : null,
          body: ResponsiveBody(
            child: switch (state) {
              GradebookState(loading: true) => const Center(
                child: CircularProgressIndicator(),
              ),
              GradebookState(failure: final f?) when state.targets.isEmpty =>
                GradeErrorView(failure: f, onRetry: cubit.load),
              GradebookState(targets: []) => const MessageView(
                'Anda belum mengampu mapel di tahun ajaran aktif.',
              ),
              GradebookState(terms: []) => const MessageView(
                'Belum ada semester di tahun ajaran aktif. Hubungi admin '
                'sekolah.',
              ),
              _ => _Body(state: state),
            },
          ),
        );
      },
    ),
  );
}

class _Body extends StatelessWidget {
  const _Body({required this.state});

  final GradebookState state;

  @override
  Widget build(BuildContext context) {
    final cubit = context.read<GradebookCubit>();
    return RefreshIndicator(
      onRefresh: cubit.refresh,
      child: ListView(
        padding: const EdgeInsets.fromLTRB(16, 16, 16, 96),
        children: [
          DropdownButtonFormField<String>(
            key: const Key('class-subject'),
            isExpanded: true,
            initialValue: state.target?.id,
            decoration: const InputDecoration(labelText: 'Mapel & kelas'),
            items: [
              for (final t in state.targets)
                DropdownMenuItem(
                  value: t.id,
                  child: Text(t.label, overflow: TextOverflow.ellipsis),
                ),
            ],
            onChanged: (id) =>
                cubit.selectTarget(state.targets.firstWhere((t) => t.id == id)),
          ),
          const SizedBox(height: 12),
          DropdownButtonFormField<String>(
            key: const Key('term'),
            isExpanded: true,
            initialValue: state.term?.id,
            decoration: const InputDecoration(labelText: 'Semester'),
            items: [
              for (final t in state.terms)
                DropdownMenuItem(
                  value: t.id,
                  child: Text(t.name, overflow: TextOverflow.ellipsis),
                ),
            ],
            onChanged: (id) =>
                cubit.selectTerm(state.terms.firstWhere((t) => t.id == id)),
          ),
          const SizedBox(height: 16),
          if (state.loadingItems)
            const Padding(
              padding: EdgeInsets.all(24),
              child: Center(child: CircularProgressIndicator()),
            )
          else if (state.failure case final f?)
            GradeErrorView(failure: f, onRetry: cubit.refresh, center: false)
          else if (state.items.isEmpty)
            const Padding(
              padding: EdgeInsets.all(24),
              child: Text(
                'Belum ada item nilai. Ketuk "Tambah item nilai" untuk '
                'membuat yang pertama.',
                textAlign: TextAlign.center,
              ),
            )
          else
            for (final item in state.items) _ItemTile(item: item),
        ],
      ),
    );
  }
}

class _ItemTile extends StatelessWidget {
  const _ItemTile({required this.item});

  final GradeItem item;

  @override
  Widget build(BuildContext context) => Card(
    margin: const EdgeInsets.only(bottom: 8),
    child: ListTile(
      title: Text(item.title, maxLines: 2, overflow: TextOverflow.ellipsis),
      subtitle: Text(
        '${item.kind.label} · Bobot ${item.weight} · Maks ${item.maxScore}'
        '${item.linked ? ' · dari tugas' : ''}',
      ),
      trailing: Text(
        '${item.gradedCount}/${item.studentCount}',
        semanticsLabel:
            '${item.gradedCount} dari ${item.studentCount} sudah dinilai',
      ),
      onTap: () async {
        await context.push(Routes.gradeItem(item.id));
        if (context.mounted) await context.read<GradebookCubit>().refresh();
      },
    ),
  );
}
