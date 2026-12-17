import 'package:dio/dio.dart';

import 'announcement_models.dart';

enum AnnouncementFailure { notFound, network, unknown }

class AnnouncementException implements Exception {
  const AnnouncementException(this.failure);

  final AnnouncementFailure failure;

  @override
  String toString() => 'AnnouncementException($failure)';
}

String announcementMessage(AnnouncementFailure failure) => switch (failure) {
  AnnouncementFailure.notFound => 'Pengumuman tidak ditemukan.',
  AnnouncementFailure.network => 'Tidak dapat terhubung ke server.',
  AnnouncementFailure.unknown => 'Terjadi kesalahan. Coba lagi.',
};

/// Published announcements for the user's audiences.
class AnnouncementsApi {
  AnnouncementsApi(this._dio);

  final Dio _dio;

  Future<AnnouncementPage> list({String? cursor}) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>(
      '/v1/announcements',
      queryParameters: {'cursor': ?cursor},
    );
    return AnnouncementPage.fromJson(res.data!);
  });

  Future<Announcement> detail(String id) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>('/v1/announcements/$id');
    return Announcement.fromJson(res.data!);
  });

  Future<T> _call<T>(Future<T> Function() run) async {
    try {
      return await run();
    } on DioException catch (e) {
      final status = e.response?.statusCode;
      throw AnnouncementException(switch (status) {
        404 => AnnouncementFailure.notFound,
        null => AnnouncementFailure.network,
        _ => AnnouncementFailure.unknown,
      });
    }
  }
}
