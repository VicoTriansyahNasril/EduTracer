import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../app/router.dart';
import '../../../core/ui/responsive.dart';
import '../data/grade_models.dart';
import '../data/grades_api.dart';
import 'grade_widgets.dart';
import 'my_grades_cubit.dart';

/// "Nilai saya": the student's averages and scores per subject in a term.
class MyGradesPage extends StatelessWidget {
  const MyGradesPage({super.key, this.studentId});

  /// A linked child's grades (parents).
  final String? studentId;

  @override
  Widget build(BuildContext context) => BlocProvider(
    create: (context) =>
        MyGradesCubit(context.read<GradesApi>(), studentId: studentId)..load(),
    child: Scaffold(
      appBar: AppBar(
        title: Text(studentId == null ? 'Nilai Saya' : 'Nilai Anak'),
        actions: [
          IconButton(
            tooltip: 'Rapot',
            onPressed: () =>
                context.push(Routes.reportCardsOf(studentId: studentId)),
            icon: const Icon(Icons.description_outlined),
          ),
        ],
      ),
      body: ResponsiveBody(
        maxWidth: kWideContentWidth,
        child: BlocBuilder<MyGradesCubit, MyGradesState>(
          builder: (context, state) => switch (state) {
            MyGradesLoading() => const Center(
              child: CircularProgressIndicator(),
            ),
            MyGradesFailed(:final failure) => GradeErrorView(
              failure: failure,
              onRetry: context.read<MyGradesCubit>().reload,
            ),
            MyGradesLoaded(:final grades) when grades.term == null =>
              const MessageView('Belum ada semester di tahun ajaran aktif.'),
            MyGradesLoaded(:final grades) => _Body(grades: grades),
          },
        ),
      ),
    ),
  );
}

class _Body extends StatelessWidget {
  const _Body({required this.grades});

  final MyGrades grades;

  @override
  Widget build(BuildContext context) {
    final cubit = context.read<MyGradesCubit>();
    return RefreshIndicator(
      onRefresh: cubit.reload,
      child: ListView(
        key: const Key('my-grades'),
        padding: const EdgeInsets.all(16),
        children: [
          if (grades.terms.length > 1) ...[
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final t in grades.terms)
                  ChoiceChip(
                    label: Text(t.name),
                    selected: t.id == grades.term?.id,
                    onSelected: (_) => cubit.load(termId: t.id),
                  ),
              ],
            ),
            const SizedBox(height: 12),
          ],
          AverageCard(
            label: grades.className == null
                ? 'Rata-rata ${grades.term!.name}'
                : 'Rata-rata ${grades.term!.name} · Kelas ${grades.className}',
            average: grades.average,
          ),
          const SizedBox(height: 12),
          if (grades.subjects.isEmpty)
            const Padding(
              padding: EdgeInsets.all(24),
              child: Text(
                'Belum ada mapel di kelas Anda untuk semester ini.',
                textAlign: TextAlign.center,
              ),
            )
          else
            AdaptiveGrid(
              children: [
                for (final s in grades.subjects) _SubjectCard(subject: s),
              ],
            ),
        ],
      ),
    );
  }
}

class _SubjectCard extends StatelessWidget {
  const _SubjectCard({required this.subject});

  final SubjectGrades subject;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Card(
      margin: EdgeInsets.zero,
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: Text(
                    subject.subjectName,
                    style: theme.textTheme.titleMedium,
                  ),
                ),
                const SizedBox(width: 12),
                Text(
                  formatAverage(subject.average),
                  style: theme.textTheme.titleLarge,
                ),
              ],
            ),
            if (subject.teacher case final teacher?)
              Text(teacher, style: theme.textTheme.bodySmall),
            const SizedBox(height: 8),
            if (subject.items.isEmpty)
              const Text('Belum ada nilai.')
            else
              for (final i in subject.items)
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: 4),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Expanded(child: Text('${i.kind.label} · ${i.title}')),
                      const SizedBox(width: 12),
                      Text(i.score == null ? '—' : '${i.score}/${i.maxScore}'),
                    ],
                  ),
                ),
          ],
        ),
      ),
    );
  }
}
