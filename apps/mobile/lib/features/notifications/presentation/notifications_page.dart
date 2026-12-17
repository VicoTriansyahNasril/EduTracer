import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/ui/responsive.dart';
import '../../attendance/data/attendance_models.dart';
import 'notifications_cubit.dart';

/// Notification history of the active school (newest first).
class NotificationsPage extends StatelessWidget {
  const NotificationsPage({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('Notifikasi'),
        actions: [
          IconButton(
            tooltip: 'Tandai semua dibaca',
            onPressed: () => context.read<NotificationsCubit>().markAllRead(),
            icon: const Icon(Icons.done_all),
          ),
        ],
      ),
      body: BlocBuilder<NotificationsCubit, NotificationsState>(
        builder: (context, state) =>
            ResponsiveBody(child: _body(context, state)),
      ),
    );
  }

  Widget _body(BuildContext context, NotificationsState state) {
    final cubit = context.read<NotificationsCubit>();
    if (state.loading && state.items.isEmpty) {
      return const Center(child: CircularProgressIndicator());
    }
    if (state.failed && state.items.isEmpty) {
      return Center(
        child: OutlinedButton(
          onPressed: cubit.load,
          child: const Text('Coba lagi'),
        ),
      );
    }
    if (state.items.isEmpty) {
      return const Center(child: Text('Belum ada notifikasi'));
    }
    return RefreshIndicator(
      onRefresh: cubit.load,
      child: ListView.separated(
        itemCount: state.items.length,
        separatorBuilder: (_, _) => const Divider(height: 1),
        itemBuilder: (context, i) {
          final n = state.items[i];
          return ListTile(
            leading: Icon(
              n.isRead ? Icons.notifications_none : Icons.notifications_active,
            ),
            title: Text(
              n.title,
              style: n.isRead
                  ? null
                  : const TextStyle(fontWeight: FontWeight.bold),
            ),
            subtitle: Text('${n.body}\n${formatDate(n.createdAt)}'),
            isThreeLine: true,
            onTap: () => cubit.markRead(n),
          );
        },
      ),
    );
  }
}
