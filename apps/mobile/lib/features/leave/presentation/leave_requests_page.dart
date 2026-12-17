import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../app/router.dart';
import '../../../core/ui/responsive.dart';
import '../data/leave_api.dart';
import '../data/leave_models.dart';
import 'leave_list_cubit.dart';
import 'leave_widgets.dart';

/// "Surat Izin": requests the user may see (a parent's child with
/// [studentId]); students and parents can submit a new one.
class LeaveRequestsPage extends StatelessWidget {
  const LeaveRequestsPage({super.key, this.studentId, this.canSubmit = false});

  final String? studentId;

  /// Shows "Ajukan izin" (students, or parents for [studentId]).
  final bool canSubmit;

  @override
  Widget build(BuildContext context) => BlocProvider(
    create: (context) =>
        LeaveListCubit(context.read<LeaveApi>(), studentId: studentId)..load(),
    child: Builder(
      builder: (context) => Scaffold(
        appBar: AppBar(title: const Text('Surat Izin')),
        floatingActionButton: canSubmit
            ? FloatingActionButton.extended(
                key: const Key('new-leave'),
                tooltip: 'Ajukan izin',
                // Icon only when a large font would not fit the label.
                isExtended:
                    MediaQuery.textScalerOf(context).scale(10) < 15 ||
                    MediaQuery.sizeOf(context).width >= 600,
                onPressed: () async {
                  final cubit = context.read<LeaveListCubit>();
                  final created = await context.push<bool>(
                    Routes.forChild(Routes.leaveNew, studentId),
                  );
                  if (created ?? false) await cubit.load();
                },
                icon: const Icon(Icons.add),
                label: const Text('Ajukan izin'),
              )
            : null,
        body: ResponsiveBody(
          child: BlocBuilder<LeaveListCubit, LeaveListState>(
            builder: (context, state) => Column(
              children: [
                _Filter(selected: state.status),
                Expanded(
                  child: switch (state) {
                    LeaveListLoading() => const Center(
                      child: CircularProgressIndicator(),
                    ),
                    LeaveListFailed(:final failure) => LeaveErrorView(
                      failure: failure,
                      onRetry: context.read<LeaveListCubit>().load,
                    ),
                    LeaveListLoaded(:final items) when items.isEmpty =>
                      const Center(
                        child: SingleChildScrollView(
                          padding: EdgeInsets.all(24),
                          child: Text(
                            'Belum ada surat izin.',
                            textAlign: TextAlign.center,
                          ),
                        ),
                      ),
                    LeaveListLoaded() => _List(
                      state: state,
                      bottomPadding: canSubmit ? 96 : 16,
                    ),
                  },
                ),
              ],
            ),
          ),
        ),
      ),
    ),
  );
}

class _Filter extends StatelessWidget {
  const _Filter({required this.selected});

  final LeaveStatus? selected;

  @override
  Widget build(BuildContext context) {
    final cubit = context.read<LeaveListCubit>();
    return SingleChildScrollView(
      scrollDirection: Axis.horizontal,
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
      child: Row(
        children: [
          for (final s in <LeaveStatus?>[
            null,
            LeaveStatus.pending,
            LeaveStatus.approved,
            LeaveStatus.rejected,
          ])
            Padding(
              padding: const EdgeInsetsDirectional.only(end: 8),
              child: ChoiceChip(
                label: Text(s?.label ?? 'Semua'),
                selected: s == selected,
                onSelected: (_) => cubit.filter(s),
              ),
            ),
        ],
      ),
    );
  }
}

class _List extends StatelessWidget {
  const _List({required this.state, required this.bottomPadding});

  final LeaveListLoaded state;
  final double bottomPadding;

  @override
  Widget build(BuildContext context) {
    final cubit = context.read<LeaveListCubit>();
    return RefreshIndicator(
      onRefresh: cubit.load,
      child: NotificationListener<ScrollNotification>(
        onNotification: (n) {
          if (n.metrics.extentAfter < 200) cubit.loadMore();
          return false;
        },
        child: ListView.separated(
          key: const Key('leave-requests'),
          padding: EdgeInsets.only(bottom: bottomPadding),
          itemCount: state.items.length + (state.loadingMore ? 1 : 0),
          separatorBuilder: (_, _) => const Divider(height: 1),
          itemBuilder: (context, i) {
            if (i == state.items.length) {
              return const Padding(
                padding: EdgeInsets.all(16),
                child: Center(child: CircularProgressIndicator()),
              );
            }
            final r = state.items[i];
            return ListTile(
              title: Text(
                r.className == null
                    ? r.studentName
                    : '${r.studentName} · ${r.className}',
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
              ),
              subtitle: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text('${r.kind.label} · ${r.range}'),
                  const SizedBox(height: 4),
                  LeaveStatusChip(status: r.status),
                ],
              ),
              onTap: () async {
                await context.push(Routes.leave(r.id));
                if (context.mounted) await cubit.load();
              },
            );
          },
        ),
      ),
    );
  }
}
