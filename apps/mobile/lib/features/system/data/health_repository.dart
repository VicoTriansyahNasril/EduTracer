import 'package:dio/dio.dart';

import '../../../core/network/api_client.dart';

/// Result of probing the API's `/health` endpoint.
class ApiHealth {
  const ApiHealth({required this.status, required this.version});

  final String status;
  final String version;

  bool get isOk => status == 'ok';
}

class HealthRepository {
  HealthRepository(this._api);

  final ApiClient _api;

  Future<ApiHealth> check() async {
    final res = await _api.dio.get<Map<String, dynamic>>('/health');
    final data = res.data;
    if (data == null) {
      throw DioException(
        requestOptions: res.requestOptions,
        message: 'Empty health response',
      );
    }
    return ApiHealth(
      status: data['status'] as String? ?? 'unknown',
      version: data['version'] as String? ?? '-',
    );
  }
}
